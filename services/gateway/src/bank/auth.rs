use crate::guard::TableError;
use crate::guard::WindowCounts;
use facepay_platform::Secret;
use sha2::Digest;
use sha2::Sha256;
use std::net::IpAddr;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

/// A random 256-bit key written as base64url is 43 characters, as hex 64.
const MIN_BASE64URL_CHARS: usize = 43;

const MIN_HEX_CHARS: usize = 64;

/// A key with fewer distinct characters than this is repetitive, not random.
const MIN_DISTINCT_CHARS: usize = 12;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ApiKeyError {
    #[error(
        "the bank API key needs at least 256 bits of randomness: 43 base64url or 64 hex characters"
    )]
    TooWeak,
}

/// Checks the partner API key. Only a SHA-256 digest of the configured key is kept, and both
/// digests are compared in constant time, so neither the key's length nor the position of the
/// first wrong byte shows in the response time.
pub struct ApiKeyAuth {
    digest: [u8; 32],
}

impl std::fmt::Debug for ApiKeyAuth {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("ApiKeyAuth(<redacted>)")
    }
}

impl ApiKeyAuth {
    /// Accepts only a key that looks like 256 random bits: long enough, from the base64url
    /// or hex alphabet, and not a few characters repeated.
    pub fn new(key: &Secret) -> Result<Self, ApiKeyError> {
        let key = key.expose();
        let base64url = key.len() >= MIN_BASE64URL_CHARS
            && key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        let hex = key.len() >= MIN_HEX_CHARS && key.bytes().all(|byte| byte.is_ascii_hexdigit());
        let mut seen = [false; 256];

        for byte in key.bytes() {
            seen[usize::from(byte)] = true;
        }

        let distinct = seen.iter().filter(|present| **present).count();

        if !(base64url || hex) || distinct < MIN_DISTINCT_CHARS {
            return Err(ApiKeyError::TooWeak);
        }

        Ok(Self {
            digest: Sha256::digest(key.as_bytes()).into(),
        })
    }

    pub fn accepts(
        &self,
        presented: &str,
    ) -> bool {
        let presented: [u8; 32] = Sha256::digest(presented.as_bytes()).into();

        presented
            .iter()
            .zip(&self.digest)
            .fold(0_u8, |difference, (left, right)| {
                difference | (left ^ right)
            })
            == 0
    }
}

/// What recording a failed key attempt led to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    Counted,
    /// This failure used up the budget: the peer is locked out from now on.
    LockoutStarted,
}

/// Locks a peer out after too many wrong keys. The lockout is checked BEFORE the key is
/// compared, so a locked-out peer cannot keep guessing; it lasts one window. Peers are told
/// apart by address where the transport gives one; all unknown peers share one bucket.
#[derive(Debug)]
pub struct FailureThrottle {
    budget: u32,
    failures: WindowCounts<Option<IpAddr>>,
    refused_while_locked: AtomicU64,
}

impl FailureThrottle {
    pub fn new(
        budget: u32,
        window: Duration,
    ) -> Self {
        Self {
            budget,
            failures: WindowCounts::new(window),
            refused_while_locked: AtomicU64::new(0),
        }
    }

    /// Seconds until the lockout of `peer` ends, if it is locked out. A throttle whose state
    /// cannot be read counts every peer as locked out.
    pub(crate) fn locked_for(
        &self,
        peer: Option<IpAddr>,
        now: Instant,
    ) -> Option<u64> {
        match self.failures.current(&peer, now) {
            Ok(Some(tally)) if tally.count >= self.budget => Some(tally.retry_after_seconds()),
            Ok(_) => None,
            Err(TableError::Poisoned | TableError::Full) => {
                Some(self.failures.window().as_secs().max(1))
            }
        }
    }

    pub(crate) fn record_failure(
        &self,
        peer: Option<IpAddr>,
        now: Instant,
    ) -> Failure {
        match self.failures.add(peer, now) {
            Ok(tally) if tally.count == self.budget => Failure::LockoutStarted,
            Ok(_) | Err(TableError::Poisoned | TableError::Full) => Failure::Counted,
        }
    }

    /// Counts a request refused because of a lockout; the total keeps a flood visible
    /// without one audit row per request.
    pub(crate) fn note_refused(&self) -> u64 {
        self.refused_while_locked.fetch_add(1, Ordering::Relaxed) + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use std::net::Ipv4Addr;
    use std::net::Ipv6Addr;

    const BASE64URL_43: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLM-_01";
    const HEX_64: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn api_key_auth_enforces_length_alphabet_and_distinct_character_requirements() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        assert_eq!(BASE64URL_43.len(), MIN_BASE64URL_CHARS);
        assert_eq!(HEX_64.len(), MIN_HEX_CHARS);
        assert!(ApiKeyAuth::new(&Secret::new(BASE64URL_43)).is_ok());
        assert!(ApiKeyAuth::new(&Secret::new(HEX_64)).is_ok());

        let too_short = &BASE64URL_43[..MIN_BASE64URL_CHARS - 1];
        let low_entropy = "0123456789a".repeat(6);
        let with_plus = format!("{BASE64URL_43}+");
        let with_slash = format!("{BASE64URL_43}/");
        let with_padding = format!("{BASE64URL_43}=");
        let with_space = format!("{BASE64URL_43} ");

        for weak in [
            "",
            too_short,
            &low_entropy,
            &with_plus,
            &with_slash,
            &with_padding,
            &with_space,
        ] {
            assert_eq!(
                ApiKeyAuth::new(&Secret::new(weak)).unwrap_err(),
                ApiKeyError::TooWeak,
                "{weak:?}"
            );
        }
    }

    #[test]
    fn api_key_auth_accepts_only_an_exact_match() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let auth = ApiKeyAuth::new(&Secret::new(BASE64URL_43)).unwrap();
        let prefix = &BASE64URL_43[..BASE64URL_43.len() - 1];
        let extended = format!("{BASE64URL_43}x");
        let flipped_start = format!("A{}", &BASE64URL_43[1..]);
        let flipped_end = format!("{prefix}2");
        let short = "wrong";

        assert!(auth.accepts(BASE64URL_43));

        for candidate in [
            "",
            short,
            prefix,
            &extended,
            &flipped_start,
            &flipped_end,
            HEX_64,
        ] {
            assert!(!auth.accepts(candidate), "{candidate:?}");
        }
    }

    #[test]
    fn api_key_auth_debug_output_redacts_the_secret() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let auth = ApiKeyAuth::new(&Secret::new(BASE64URL_43)).unwrap();

        assert_eq!(format!("{auth:?}"), "ApiKeyAuth(<redacted>)");
    }

    #[test]
    fn failure_throttle_locks_out_after_budget_and_resets_at_window_boundary() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let window = Duration::from_secs(60);
        let throttle = FailureThrottle::new(3, window);
        let peer = Some(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let start = Instant::now();

        assert_eq!(throttle.locked_for(peer, start), None);
        assert_eq!(throttle.record_failure(peer, start), Failure::Counted);
        assert_eq!(throttle.locked_for(peer, start), None);
        assert_eq!(throttle.record_failure(peer, start), Failure::Counted);
        assert_eq!(throttle.locked_for(peer, start), None);
        assert_eq!(
            throttle.record_failure(peer, start),
            Failure::LockoutStarted
        );
        assert_eq!(
            throttle.locked_for(peer, start + Duration::from_secs(10)),
            Some(50)
        );
        assert_eq!(
            throttle.locked_for(
                peer,
                (start + window)
                    .checked_sub(Duration::from_millis(1))
                    .unwrap(),
            ),
            Some(1)
        );
        assert_eq!(throttle.note_refused(), 1);
        assert_eq!(throttle.note_refused(), 2);
        assert_eq!(throttle.locked_for(peer, start + window), None);
        assert_eq!(
            throttle.record_failure(peer, start + window),
            Failure::Counted
        );
    }

    #[test]
    fn failure_throttle_isolates_peers_by_ip_address() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let throttle = FailureThrottle::new(1, Duration::from_secs(60));
        let first = Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)));
        let second = Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)));
        let ipv6 = Some(IpAddr::V6(Ipv6Addr::LOCALHOST));
        let start = Instant::now();

        assert_eq!(
            throttle.record_failure(first, start),
            Failure::LockoutStarted
        );
        assert_eq!(throttle.locked_for(first, start), Some(60));
        assert_eq!(throttle.locked_for(second, start), None);
        assert_eq!(throttle.locked_for(ipv6, start), None);
        assert_eq!(throttle.locked_for(None, start), None);

        assert_eq!(
            throttle.record_failure(None, start),
            Failure::LockoutStarted
        );
        assert_eq!(throttle.locked_for(None, start), Some(60));
        assert_eq!(throttle.locked_for(second, start), None);
    }
}
