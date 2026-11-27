use crate::CertFingerprint;
use crate::hex_lower;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject as _;
use sha2::Digest as _;
use sha2::Sha256;
use x509_parser::prelude::FromDer as _;
use x509_parser::prelude::X509Certificate;

/// Android Hardware Key Attestation X.509 extension OID (`1.3.6.1.4.1.11129.2.1.17`).
pub const ANDROID_KEY_ATTESTATION_OID: &str = "1.3.6.1.4.1.11129.2.1.17";

/// Security level reported inside Android `KeyDescription`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AttestationSecurityLevel {
    Software = 0,
    TrustedEnvironment = 1,
    StrongBox = 2,
}

impl AttestationSecurityLevel {
    fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Software),
            1 => Some(Self::TrustedEnvironment),
            2 => Some(Self::StrongBox),
            _ => None,
        }
    }
}

/// Verified Boot state from Android `RootOfTrust`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifiedBootState {
    Verified = 0,
    SelfSigned = 1,
    Unverified = 2,
    Failed = 3,
}

impl VerifiedBootState {
    fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Verified),
            1 => Some(Self::SelfSigned),
            2 => Some(Self::Unverified),
            3 => Some(Self::Failed),
            _ => None,
        }
    }
}

/// Policy enforced by [`AndroidKeyAttestationVerifier`].
#[derive(Debug, Clone)]
pub struct AttestationPolicy {
    /// Minimum required security level for both attestation and keymaster (default: TEE).
    pub min_security_level: AttestationSecurityLevel,
    /// Require `RootOfTrust.deviceLocked == true` and `verifiedBootState == Verified`.
    pub require_locked_verified_boot: bool,
    /// DER-encoded trusted attestation root certificates (Google Hardware Attestation roots or
    /// bank-managed device attestation CA). Empty means fail-closed unless
    /// `allow_self_signed_root` is explicitly set (test-only).
    pub trusted_root_ders: Vec<Vec<u8>>,
}

impl AttestationPolicy {
    /// Strict production policy: hardware TEE (or `StrongBox`), locked verified boot, and explicit
    /// trusted attestation roots.
    pub fn hardware_tee(trusted_root_ders: Vec<Vec<u8>>) -> Self {
        Self {
            min_security_level: AttestationSecurityLevel::TrustedEnvironment,
            require_locked_verified_boot: true,
            trusted_root_ders,
        }
    }

    /// Strictest policy requiring a dedicated `StrongBox` secure element.
    pub fn strongbox(trusted_root_ders: Vec<Vec<u8>>) -> Self {
        Self {
            min_security_level: AttestationSecurityLevel::StrongBox,
            require_locked_verified_boot: true,
            trusted_root_ders,
        }
    }
}

/// Parsed and verified facts from an Android Key Attestation certificate chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedAttestation {
    pub leaf_fingerprint: CertFingerprint,
    pub attestation_security_level: AttestationSecurityLevel,
    pub keymaster_security_level: AttestationSecurityLevel,
    pub device_locked: Option<bool>,
    pub verified_boot_state: Option<VerifiedBootState>,
    pub chain_length: usize,
}

/// Reasons an Android Hardware Key Attestation chain was rejected (always fail-closed).
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum AttestationError {
    #[error("attestation policy has no trusted root certificates")]
    NoTrustedRoots,
    #[error("invalid PEM certificate chain: {0}")]
    InvalidPem(String),
    #[error("attestation chain is empty")]
    EmptyChain,
    #[error("invalid X.509 certificate at index {index}: {reason}")]
    InvalidCertificate { index: usize, reason: String },
    #[error("leaf certificate fingerprint does not match expected terminal fingerprint")]
    FingerprintMismatch,
    #[error("certificate chain signature verification failed at index {index}: {reason}")]
    BrokenChain { index: usize, reason: String },
    #[error("attestation root certificate is not in the trusted root set")]
    UntrustedRoot,
    #[error("certificate at index {index} signs another certificate but is not a CA")]
    NotCertificateAuthority { index: usize },
    #[error("leaf certificate is missing the Android Key Attestation extension")]
    MissingExtension,
    #[error("malformed Android KeyDescription ASN.1 payload: {0}")]
    MalformedExtension(String),
    #[error("attestation challenge does not match expected value")]
    ChallengeMismatch,
    #[error("security level {actual:?} is below required minimum {required:?}")]
    InsufficientSecurityLevel {
        actual: AttestationSecurityLevel,
        required: AttestationSecurityLevel,
    },
    #[error("device bootloader is not locked or verified boot state is not Verified")]
    BootStateNotVerified,
}

/// Verifier for Android Hardware Key Attestation X.509 chains (TEE / `StrongBox`).
#[derive(Debug, Clone)]
pub struct AndroidKeyAttestationVerifier {
    policy: AttestationPolicy,
}

impl AndroidKeyAttestationVerifier {
    pub fn new(policy: AttestationPolicy) -> Self {
        Self { policy }
    }

    /// Parses a PEM certificate chain (leaf first, root last), verifies cryptographic signatures
    /// up to a trusted root, verifies leaf fingerprint binding, and validates the Android
    /// `KeyDescription` extension against `expected_challenge` and `self.policy`.
    pub fn verify_pem_chain(
        &self,
        chain_pem: &str,
        expected_fingerprint: &CertFingerprint,
        expected_challenge: &[u8],
    ) -> Result<VerifiedAttestation, AttestationError> {
        if self.policy.trusted_root_ders.is_empty() {
            return Err(AttestationError::NoTrustedRoots);
        }

        let ders = CertificateDer::pem_slice_iter(chain_pem.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| AttestationError::InvalidPem(error.to_string()))?;

        if ders.is_empty() {
            return Err(AttestationError::EmptyChain);
        }

        let certs = ders
            .iter()
            .enumerate()
            .map(|(index, der)| {
                X509Certificate::from_der(der.as_ref())
                    .map(|(_, cert)| cert)
                    .map_err(|error| AttestationError::InvalidCertificate {
                        index,
                        reason: error.to_string(),
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;

        let leaf_digest = hex_lower(&Sha256::digest(ders[0].as_ref()));
        let leaf_fingerprint = CertFingerprint::parse(&leaf_digest)
            .map_err(|error| AttestationError::InvalidPem(error.to_string()))?;

        if &leaf_fingerprint != expected_fingerprint {
            return Err(AttestationError::FingerprintMismatch);
        }

        self.verify_chain_trust(&ders, &certs)?;

        let ext = certs[0]
            .extensions()
            .iter()
            .find(|extension| extension.oid.to_id_string() == ANDROID_KEY_ATTESTATION_OID)
            .ok_or(AttestationError::MissingExtension)?;
        let parsed = parse_key_description(ext.value)?;

        self.enforce_policy(&parsed, expected_challenge)?;

        Ok(VerifiedAttestation {
            leaf_fingerprint,
            attestation_security_level: parsed.attestation_security_level,
            keymaster_security_level: parsed.keymaster_security_level,
            device_locked: parsed.device_locked,
            verified_boot_state: parsed.verified_boot_state,
            chain_length: certs.len(),
        })
    }

    fn verify_chain_trust(
        &self,
        ders: &[CertificateDer<'_>],
        certs: &[X509Certificate<'_>],
    ) -> Result<(), AttestationError> {
        for (index, issuer) in certs.iter().enumerate().skip(1) {
            Self::require_certificate_authority(index, issuer)?;
        }

        for index in 0..certs.len().saturating_sub(1) {
            certs[index]
                .verify_signature(Some(certs[index + 1].public_key()))
                .map_err(|error| AttestationError::BrokenChain {
                    index,
                    reason: error.to_string(),
                })?;
        }

        let top_der = ders[ders.len() - 1].as_ref();
        let top_cert = &certs[certs.len() - 1];
        let anchored = self.policy.trusted_root_ders.iter().any(|root_der| {
            root_der.as_slice() == top_der
                || X509Certificate::from_der(root_der).is_ok_and(|(_, root)| {
                    top_cert.verify_signature(Some(root.public_key())).is_ok()
                })
        });

        if !anchored {
            return Err(AttestationError::UntrustedRoot);
        }

        Ok(())
    }

    /// An attested key is usable by the app for arbitrary signatures, so a genuine attestation
    /// leaf could sign a forged leaf with a fabricated `KeyDescription`. Only a CA may issue.
    fn require_certificate_authority(
        index: usize,
        cert: &X509Certificate<'_>,
    ) -> Result<(), AttestationError> {
        let refused = AttestationError::NotCertificateAuthority { index };
        let is_ca = cert
            .basic_constraints()
            .map_err(|_| refused.clone())?
            .is_some_and(|constraints| constraints.value.ca);
        let may_sign_certificates = cert
            .key_usage()
            .map_err(|_| refused.clone())?
            .is_none_or(|usage| usage.value.key_cert_sign());

        if is_ca && may_sign_certificates {
            Ok(())
        } else {
            Err(refused)
        }
    }

    fn enforce_policy(
        &self,
        parsed: &ParsedKeyDescription,
        expected_challenge: &[u8],
    ) -> Result<(), AttestationError> {
        if parsed.challenge != expected_challenge {
            return Err(AttestationError::ChallengeMismatch);
        }

        if parsed.attestation_security_level < self.policy.min_security_level {
            return Err(AttestationError::InsufficientSecurityLevel {
                actual: parsed.attestation_security_level,
                required: self.policy.min_security_level,
            });
        }

        if parsed.keymaster_security_level < self.policy.min_security_level {
            return Err(AttestationError::InsufficientSecurityLevel {
                actual: parsed.keymaster_security_level,
                required: self.policy.min_security_level,
            });
        }

        if self.policy.require_locked_verified_boot
            && (parsed.device_locked != Some(true)
                || parsed.verified_boot_state != Some(VerifiedBootState::Verified))
        {
            return Err(AttestationError::BootStateNotVerified);
        }

        Ok(())
    }
}

struct ParsedKeyDescription {
    attestation_security_level: AttestationSecurityLevel,
    keymaster_security_level: AttestationSecurityLevel,
    challenge: Vec<u8>,
    device_locked: Option<bool>,
    verified_boot_state: Option<VerifiedBootState>,
}

/// Minimal strict DER TLV reader for Android `KeyDescription` (`SEQUENCE`).
fn parse_key_description(der: &[u8]) -> Result<ParsedKeyDescription, AttestationError> {
    let (tag, body, rest) = read_tlv(der)?;

    if tag != 0x30 || !rest.is_empty() {
        return Err(AttestationError::MalformedExtension(
            "expected outer SEQUENCE".to_owned(),
        ));
    }

    // 1. attestationVersion INTEGER
    let (tag, _, cursor) = read_tlv(body)?;
    if tag != 0x02 {
        return Err(AttestationError::MalformedExtension(
            "expected attestationVersion INTEGER".to_owned(),
        ));
    }

    // 2. attestationSecurityLevel ENUMERATED
    let (tag, val, cursor) = read_tlv(cursor)?;
    if tag != 0x0A || val.len() != 1 {
        return Err(AttestationError::MalformedExtension(
            "expected attestationSecurityLevel ENUMERATED".to_owned(),
        ));
    }
    let attestation_security_level =
        AttestationSecurityLevel::from_u8(val[0]).ok_or_else(|| {
            AttestationError::MalformedExtension("unknown attestationSecurityLevel".to_owned())
        })?;

    // 3. keymasterVersion INTEGER
    let (tag, _, cursor) = read_tlv(cursor)?;
    if tag != 0x02 {
        return Err(AttestationError::MalformedExtension(
            "expected keymasterVersion INTEGER".to_owned(),
        ));
    }

    // 4. keymasterSecurityLevel ENUMERATED
    let (tag, val, cursor) = read_tlv(cursor)?;
    if tag != 0x0A || val.len() != 1 {
        return Err(AttestationError::MalformedExtension(
            "expected keymasterSecurityLevel ENUMERATED".to_owned(),
        ));
    }
    let keymaster_security_level = AttestationSecurityLevel::from_u8(val[0]).ok_or_else(|| {
        AttestationError::MalformedExtension("unknown keymasterSecurityLevel".to_owned())
    })?;

    // 5. attestationChallenge OCTET STRING
    let (tag, challenge, cursor) = read_tlv(cursor)?;
    if tag != 0x04 {
        return Err(AttestationError::MalformedExtension(
            "expected attestationChallenge OCTET STRING".to_owned(),
        ));
    }

    // 6. uniqueId OCTET STRING
    let (tag, _, cursor) = read_tlv(cursor)?;
    if tag != 0x04 {
        return Err(AttestationError::MalformedExtension(
            "expected uniqueId OCTET STRING".to_owned(),
        ));
    }

    // 7. softwareEnforced AuthorizationList SEQUENCE
    let (tag, _, cursor) = read_tlv(cursor)?;
    if tag != 0x30 {
        return Err(AttestationError::MalformedExtension(
            "expected softwareEnforced SEQUENCE".to_owned(),
        ));
    }

    // 8. teeEnforced AuthorizationList SEQUENCE
    let (tag, tee_enforced, _) = read_tlv(cursor)?;
    if tag != 0x30 {
        return Err(AttestationError::MalformedExtension(
            "expected teeEnforced SEQUENCE".to_owned(),
        ));
    }

    let (device_locked, verified_boot_state) = parse_root_of_trust(tee_enforced)?;

    Ok(ParsedKeyDescription {
        attestation_security_level,
        keymaster_security_level,
        challenge: challenge.to_vec(),
        device_locked,
        verified_boot_state,
    })
}

/// Scans `teeEnforced` for context-specific explicit tag `[704]` (`RootOfTrust`).
fn parse_root_of_trust(
    mut tee_enforced: &[u8]
) -> Result<(Option<bool>, Option<VerifiedBootState>), AttestationError> {
    while !tee_enforced.is_empty() {
        let tlv = read_full_tlv(tee_enforced)?;
        tee_enforced = tlv.rest;

        if tlv.is_context_constructed && tlv.tag_number == 704 {
            let (seq_tag, rot_body, _) = read_tlv(tlv.value)?;
            if seq_tag != 0x30 {
                return Err(AttestationError::MalformedExtension(
                    "RootOfTrust must be a SEQUENCE".to_owned(),
                ));
            }

            // verifiedBootKey OCTET STRING
            let (tag, _, cursor) = read_tlv(rot_body)?;
            if tag != 0x04 {
                return Err(AttestationError::MalformedExtension(
                    "RootOfTrust.verifiedBootKey must be OCTET STRING".to_owned(),
                ));
            }

            // deviceLocked BOOLEAN
            let (tag, locked_bytes, cursor) = read_tlv(cursor)?;
            if tag != 0x01 || locked_bytes.len() != 1 {
                return Err(AttestationError::MalformedExtension(
                    "RootOfTrust.deviceLocked must be BOOLEAN".to_owned(),
                ));
            }
            let device_locked = locked_bytes[0] != 0;

            // verifiedBootState ENUMERATED
            let (tag, boot_bytes, _) = read_tlv(cursor)?;
            if tag != 0x0A || boot_bytes.len() != 1 {
                return Err(AttestationError::MalformedExtension(
                    "RootOfTrust.verifiedBootState must be ENUMERATED".to_owned(),
                ));
            }
            let verified_boot_state =
                VerifiedBootState::from_u8(boot_bytes[0]).ok_or_else(|| {
                    AttestationError::MalformedExtension("unknown verifiedBootState".to_owned())
                })?;

            return Ok((Some(device_locked), Some(verified_boot_state)));
        }
    }

    Ok((None, None))
}

fn read_tlv(input: &[u8]) -> Result<(u8, &[u8], &[u8]), AttestationError> {
    let (&tag, after_tag) = input
        .split_first()
        .ok_or_else(|| AttestationError::MalformedExtension("unexpected EOF in tag".to_owned()))?;
    let (len, after_len) = read_der_length(after_tag)?;

    if after_len.len() < len {
        return Err(AttestationError::MalformedExtension(
            "TLV value truncated".to_owned(),
        ));
    }

    let (value, rest) = after_len.split_at(len);

    Ok((tag, value, rest))
}

struct FullTlv<'a> {
    tag_number: u32,
    is_context_constructed: bool,
    value: &'a [u8],
    rest: &'a [u8],
}

fn read_full_tlv(input: &[u8]) -> Result<FullTlv<'_>, AttestationError> {
    let (&first, mut cursor) = input
        .split_first()
        .ok_or_else(|| AttestationError::MalformedExtension("unexpected EOF in tag".to_owned()))?;
    let is_context_constructed = (first & 0xE0) == 0xA0;
    let low = first & 0x1F;
    let tag_number = if low < 0x1F {
        u32::from(low)
    } else {
        let mut number: u32 = 0;

        loop {
            let (&byte, next) = cursor.split_first().ok_or_else(|| {
                AttestationError::MalformedExtension("truncated high-tag-number".to_owned())
            })?;
            cursor = next;
            number = number.checked_shl(7).ok_or_else(|| {
                AttestationError::MalformedExtension("tag number overflow".to_owned())
            })? | u32::from(byte & 0x7F);

            if (byte & 0x80) == 0 {
                break;
            }
        }

        number
    };

    let (len, after_len) = read_der_length(cursor)?;

    if after_len.len() < len {
        return Err(AttestationError::MalformedExtension(
            "high-tag TLV value truncated".to_owned(),
        ));
    }

    let (value, rest) = after_len.split_at(len);

    Ok(FullTlv {
        tag_number,
        is_context_constructed,
        value,
        rest,
    })
}

fn read_der_length(input: &[u8]) -> Result<(usize, &[u8]), AttestationError> {
    let (&first, rest) = input.split_first().ok_or_else(|| {
        AttestationError::MalformedExtension("unexpected EOF in length".to_owned())
    })?;

    if (first & 0x80) == 0 {
        return Ok((usize::from(first), rest));
    }

    let count = usize::from(first & 0x7F);

    if count == 0 || count > 4 || rest.len() < count {
        return Err(AttestationError::MalformedExtension(
            "invalid DER length encoding".to_owned(),
        ));
    }

    let (len_bytes, after_len) = rest.split_at(count);
    let mut len: usize = 0;

    for &byte in len_bytes {
        len = (len << 8) | usize::from(byte);
    }

    Ok((len, after_len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestLogging;
    use rcgen::BasicConstraints;
    use rcgen::CertificateParams;
    use rcgen::CustomExtension;
    use rcgen::IsCa;
    use rcgen::Issuer;
    use rcgen::KeyPair;

    fn der_tlv(
        tag: &[u8],
        value: &[u8],
    ) -> Vec<u8> {
        let mut out = tag.to_vec();

        if value.len() < 128 {
            out.push(u8::try_from(value.len()).expect("len < 128"));
        } else {
            let len_bytes = u16::try_from(value.len()).expect("len < u16").to_be_bytes();
            out.push(0x82);
            out.extend_from_slice(&len_bytes);
        }

        out.extend_from_slice(value);
        out
    }

    fn build_key_description(
        att_level: u8,
        km_level: u8,
        challenge: &[u8],
        device_locked: bool,
        boot_state: u8,
    ) -> Vec<u8> {
        let mut rot_inner = Vec::new();
        rot_inner.extend_from_slice(&der_tlv(&[0x04], &[0xAA; 32]));
        rot_inner.extend_from_slice(&der_tlv(&[0x01], &[u8::from(device_locked)]));
        rot_inner.extend_from_slice(&der_tlv(&[0x0A], &[boot_state]));
        let rot_seq = der_tlv(&[0x30], &rot_inner);
        // Context-specific constructed tag 704 = 0xBF 0x85 0x40 (704 = 5 * 128 + 64)
        let rot_tagged = der_tlv(&[0xBF, 0x85, 0x40], &rot_seq);
        let tee_enforced = der_tlv(&[0x30], &rot_tagged);

        let mut body = Vec::new();
        body.extend_from_slice(&der_tlv(&[0x02], &[4]));
        body.extend_from_slice(&der_tlv(&[0x0A], &[att_level]));
        body.extend_from_slice(&der_tlv(&[0x02], &[4]));
        body.extend_from_slice(&der_tlv(&[0x0A], &[km_level]));
        body.extend_from_slice(&der_tlv(&[0x04], challenge));
        body.extend_from_slice(&der_tlv(&[0x04], &[]));
        body.extend_from_slice(&der_tlv(&[0x30], &[]));
        body.extend_from_slice(&tee_enforced);

        der_tlv(&[0x30], &body)
    }

    fn issue_attested_chain(
        att_level: u8,
        km_level: u8,
        challenge: &[u8],
        device_locked: bool,
        boot_state: u8,
    ) -> (String, Vec<u8>, CertFingerprint) {
        let mut root_params =
            CertificateParams::new(vec!["Test Attestation Root".to_owned()]).expect("root params");
        root_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let root_key = KeyPair::generate().expect("root key");
        let root_cert = root_params.self_signed(&root_key).expect("root cert");
        let issuer = Issuer::from_params(&root_params, &root_key);

        let mut leaf_params =
            CertificateParams::new(vec!["pos-terminal-01.facepay.internal".to_owned()])
                .expect("leaf params");
        let ext_payload =
            build_key_description(att_level, km_level, challenge, device_locked, boot_state);
        leaf_params
            .custom_extensions
            .push(CustomExtension::from_oid_content(
                &[1, 3, 6, 1, 4, 1, 11129, 2, 1, 17],
                ext_payload,
            ));

        let leaf_key = KeyPair::generate().expect("leaf key");
        let leaf_cert = leaf_params
            .signed_by(&leaf_key, &issuer)
            .expect("sign leaf");

        let fp_hex = hex_lower(&Sha256::digest(leaf_cert.der().as_ref()));
        let fp = CertFingerprint::parse(&fp_hex).expect("fp");
        let chain_pem = format!("{}{}", leaf_cert.pem(), root_cert.pem());

        (chain_pem, root_cert.der().as_ref().to_vec(), fp)
    }

    #[test]
    fn accepts_valid_hardware_tee_and_strongbox_chains() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));
        let challenge = b"nonce-terminal-register-42";
        let (pem, root_der, fp) = issue_attested_chain(1, 1, challenge, true, 0);
        let verifier = AndroidKeyAttestationVerifier::new(AttestationPolicy::hardware_tee(vec![
            root_der.clone(),
        ]));
        let outcome = verifier
            .verify_pem_chain(&pem, &fp, challenge)
            .expect("TEE chain must pass");

        assert_eq!(outcome.leaf_fingerprint, fp);
        assert_eq!(
            outcome.attestation_security_level,
            AttestationSecurityLevel::TrustedEnvironment
        );
        assert_eq!(outcome.device_locked, Some(true));
        assert_eq!(
            outcome.verified_boot_state,
            Some(VerifiedBootState::Verified)
        );

        let (sb_pem, sb_root, sb_fp) = issue_attested_chain(2, 2, challenge, true, 0);
        let sb_verifier =
            AndroidKeyAttestationVerifier::new(AttestationPolicy::strongbox(vec![sb_root]));
        assert!(
            sb_verifier
                .verify_pem_chain(&sb_pem, &sb_fp, challenge)
                .is_ok()
        );
    }

    #[test]
    fn rejects_software_level_wrong_challenge_unlocked_boot_and_untrusted_root() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));
        let challenge = b"expected-challenge";

        // Software-backed key rejected
        let (pem, root_der, fp) = issue_attested_chain(0, 0, challenge, true, 0);
        let verifier =
            AndroidKeyAttestationVerifier::new(AttestationPolicy::hardware_tee(vec![root_der]));
        assert!(matches!(
            verifier.verify_pem_chain(&pem, &fp, challenge),
            Err(AttestationError::InsufficientSecurityLevel { .. })
        ));

        // Wrong challenge rejected
        let (pem, root_der, fp) = issue_attested_chain(1, 1, b"wrong", true, 0);
        let verifier =
            AndroidKeyAttestationVerifier::new(AttestationPolicy::hardware_tee(vec![root_der]));
        assert_eq!(
            verifier.verify_pem_chain(&pem, &fp, challenge),
            Err(AttestationError::ChallengeMismatch)
        );

        // Unlocked bootloader rejected
        let (pem, root_der, fp) = issue_attested_chain(1, 1, challenge, false, 0);
        let verifier =
            AndroidKeyAttestationVerifier::new(AttestationPolicy::hardware_tee(vec![root_der]));
        assert_eq!(
            verifier.verify_pem_chain(&pem, &fp, challenge),
            Err(AttestationError::BootStateNotVerified)
        );

        // Untrusted root rejected
        let (pem, _, fp) = issue_attested_chain(1, 1, challenge, true, 0);
        let (_, other_root, _) = issue_attested_chain(1, 1, challenge, true, 0);
        let verifier =
            AndroidKeyAttestationVerifier::new(AttestationPolicy::hardware_tee(vec![other_root]));
        assert_eq!(
            verifier.verify_pem_chain(&pem, &fp, challenge),
            Err(AttestationError::UntrustedRoot)
        );
    }

    #[test]
    fn rejects_a_forged_leaf_signed_by_a_genuine_non_ca_attestation_leaf() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let challenge = b"server-challenge";
        let mut root_params =
            CertificateParams::new(vec!["Test Attestation Root".to_owned()]).expect("root params");
        root_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let root_key = KeyPair::generate().expect("root key");
        let root_cert = root_params.self_signed(&root_key).expect("root cert");
        let root_issuer = Issuer::from_params(&root_params, &root_key);

        let mut genuine_params =
            CertificateParams::new(vec!["genuine-unlocked-device".to_owned()]).expect("params");
        genuine_params
            .custom_extensions
            .push(CustomExtension::from_oid_content(
                &[1, 3, 6, 1, 4, 1, 11129, 2, 1, 17],
                build_key_description(1, 1, b"old", false, 2),
            ));
        let genuine_key = KeyPair::generate().expect("genuine key");
        let genuine_cert = genuine_params
            .signed_by(&genuine_key, &root_issuer)
            .expect("genuine leaf");
        let genuine_issuer = Issuer::from_params(&genuine_params, &genuine_key);

        let mut forged_params =
            CertificateParams::new(vec!["forged-locked-device".to_owned()]).expect("params");
        forged_params
            .custom_extensions
            .push(CustomExtension::from_oid_content(
                &[1, 3, 6, 1, 4, 1, 11129, 2, 1, 17],
                build_key_description(1, 1, challenge, true, 0),
            ));
        let forged_key = KeyPair::generate().expect("forged key");
        let forged_cert = forged_params
            .signed_by(&forged_key, &genuine_issuer)
            .expect("forged leaf");

        let fp = CertFingerprint::parse(&hex_lower(&Sha256::digest(forged_cert.der().as_ref())))
            .expect("fp");
        let chain_pem = format!(
            "{}{}{}",
            forged_cert.pem(),
            genuine_cert.pem(),
            root_cert.pem()
        );
        let verifier = AndroidKeyAttestationVerifier::new(AttestationPolicy::hardware_tee(vec![
            root_cert.der().as_ref().to_vec(),
        ]));

        assert_eq!(
            verifier.verify_pem_chain(&chain_pem, &fp, challenge),
            Err(AttestationError::NotCertificateAuthority { index: 1 })
        );
    }
}
