use crate::ClientCertFingerprint;
use serde::Deserialize;
use sha2::Digest;
use sha2::Sha256;
use std::collections::HashMap;
use uuid::Uuid;

/// A stable operator identifier: 1 to 64 characters of `[A-Za-z0-9._@-]`. The charset has no
/// space, `=` or control character, so the id can sit in an audit `reason` as `op=<id>` and
/// be parsed back unambiguously.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OperatorId(String);

impl OperatorId {
    pub const MAX_LENGTH: usize = 64;

    /// `None` when the text is empty, too long or has a character outside the charset.
    pub fn parse(text: &str) -> Option<Self> {
        let valid = (1..=Self::MAX_LENGTH).contains(&text.len())
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._@-".contains(&byte));

        valid.then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A stable key for the rate limiter, which is keyed by UUID.
    pub(crate) fn limiter_key(&self) -> Uuid {
        let digest = Sha256::digest(self.0.as_bytes());
        let mut bytes = [0_u8; 16];

        bytes.copy_from_slice(&digest[..16]);

        Uuid::from_bytes(bytes)
    }
}

impl std::fmt::Display for OperatorId {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// One line of `admin.operators`: an operator id and the SHA-256 fingerprint of the admin
/// certificate issued to them (`cargo xtask pki admin <id>` prints both).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminOperatorEntry {
    pub id: String,
    pub fingerprint: String,
}

/// Who may use the admin API: the registered operators by certificate fingerprint. Removing
/// an entry and restarting the gateway revokes the operator; the certificate then stays
/// useless even before it expires.
#[derive(Debug, Default)]
pub struct OperatorRegistry {
    by_fingerprint: HashMap<String, OperatorId>,
}

impl OperatorRegistry {
    /// Builds the registry; `Err` names the first invalid entry (never its fingerprint).
    pub fn from_entries(entries: &[AdminOperatorEntry]) -> Result<Self, String> {
        let mut by_fingerprint = HashMap::new();
        let mut ids = std::collections::HashSet::new();

        for entry in entries {
            let id = OperatorId::parse(&entry.id).ok_or_else(|| {
                "an operator id must have 1 to 64 characters of [A-Za-z0-9._@-]".to_owned()
            })?;

            if !Self::is_fingerprint(&entry.fingerprint) {
                return Err(format!(
                    "the fingerprint of operator {id} is not 64 lower-case hex characters"
                ));
            }

            if !ids.insert(id.clone())
                || by_fingerprint
                    .insert(entry.fingerprint.clone(), id.clone())
                    .is_some()
            {
                return Err(format!("operator {id} or its fingerprint is listed twice"));
            }
        }

        Ok(Self { by_fingerprint })
    }

    fn is_fingerprint(text: &str) -> bool {
        text.len() == 64
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }

    pub fn len(&self) -> usize {
        self.by_fingerprint.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_fingerprint.is_empty()
    }

    pub fn operator(
        &self,
        fingerprint: &ClientCertFingerprint,
    ) -> Option<&OperatorId> {
        self.by_fingerprint.get(&fingerprint.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    fn entry(
        id: &str,
        fingerprint: &str,
    ) -> AdminOperatorEntry {
        AdminOperatorEntry {
            id: id.to_owned(),
            fingerprint: fingerprint.to_owned(),
        }
    }

    #[test]
    fn an_operator_id_has_a_strict_charset_and_length() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for good in ["alice", "a.b-c_d@example", &"x".repeat(64)] {
            assert!(OperatorId::parse(good).is_some(), "{good}");
        }

        for bad in [
            "",
            "has space",
            "a=b",
            "a\nb",
            "über",
            "a/b",
            "a,b",
            &"x".repeat(65),
        ] {
            assert!(OperatorId::parse(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn the_registry_maps_a_fingerprint_to_its_operator_only() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let registry = OperatorRegistry::from_entries(&[entry("alice", &"a".repeat(64))]).unwrap();

        assert_eq!(
            registry
                .operator(&ClientCertFingerprint("a".repeat(64)))
                .map(OperatorId::as_str),
            Some("alice")
        );
        assert!(
            registry
                .operator(&ClientCertFingerprint("b".repeat(64)))
                .is_none()
        );
    }

    #[test]
    fn the_registry_refuses_bad_and_duplicate_entries() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let fingerprint = "a".repeat(64);

        for entries in [
            vec![entry("bad id", &fingerprint)],
            vec![entry("alice", "short")],
            vec![entry("alice", &"A".repeat(64))],
            vec![
                entry("alice", &fingerprint),
                entry("alice", &"b".repeat(64)),
            ],
            vec![entry("alice", &fingerprint), entry("bob", &fingerprint)],
        ] {
            assert!(OperatorRegistry::from_entries(&entries).is_err());
        }
    }
}
