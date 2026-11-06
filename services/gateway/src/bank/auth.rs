use facepay_platform::Secret;
use sha2::Digest;
use sha2::Sha256;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

/// A random 256-bit key written as base64url is 43 characters, as hex 64.
const MIN_BASE64URL_CHARS: usize = 43;

const MIN_HEX_CHARS: usize = 64;

/// A key with fewer distinct characters than this is repetitive, not random.
const MIN_DISTINCT_CHARS: usize = 12;

/// Entries of the failure table beyond which expired ones are dropped.
const PRUNE_ABOVE: usize = 4096;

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
    window: Duration,
    state: Mutex<HashMap<Option<IpAddr>, (Instant, u32)>>,
    refused_while_locked: AtomicU64,
}

impl FailureThrottle {
    pub fn new(
        budget: u32,
        window: Duration,
    ) -> Self {
        Self {
            budget,
            window,
            state: Mutex::new(HashMap::new()),
            refused_while_locked: AtomicU64::new(0),
        }
    }

    /// Seconds until the lockout of `peer` ends, if it is locked out.
    pub(crate) fn locked_for(
        &self,
        peer: Option<IpAddr>,
        now: Instant,
    ) -> Option<u64> {
        let Ok(state) = self.state.lock() else {
            return Some(self.window.as_secs().max(1));
        };
        let (since, failures) = state.get(&peer)?;
        let elapsed = now.duration_since(*since);

        (*failures >= self.budget && elapsed < self.window)
            .then(|| self.window.saturating_sub(elapsed).as_secs().max(1))
    }

    pub(crate) fn record_failure(
        &self,
        peer: Option<IpAddr>,
        now: Instant,
    ) -> Failure {
        let Ok(mut state) = self.state.lock() else {
            return Failure::Counted;
        };

        if state.len() > PRUNE_ABOVE {
            let window = self.window;

            state.retain(|_, (since, _)| now.duration_since(*since) < window);
        }

        let entry = state.entry(peer).or_insert((now, 0));

        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 0);
        }

        entry.1 = entry.1.saturating_add(1);

        if entry.1 == self.budget {
            Failure::LockoutStarted
        } else {
            Failure::Counted
        }
    }

    /// Counts a request refused because of a lockout; the total keeps a flood visible
    /// without one audit row per request.
    pub(crate) fn note_refused(&self) -> u64 {
        self.refused_while_locked.fetch_add(1, Ordering::Relaxed) + 1
    }
}
