//! Administration of the terminal registry: what the gateway's admin listener may do to the
//! `terminals` table. Kept apart from [`Directory`](crate::Directory), which the terminal API
//! uses, so the two roles of the gateway stay visible in the types.

use crate::StoreError;
use async_trait::async_trait;
use uuid::Uuid;

/// The most terminals one listing returns.
pub const TERMINAL_LIST_LIMIT: i64 = 1000;

/// Where a terminal stands. `Suspended` is what the admin API calls "blocked"; `Revoked` is
/// permanent (the database refuses every change of a revoked row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalStatus {
    Active,
    Suspended,
    Revoked,
}

impl TerminalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Suspended => "suspended",
            Self::Revoked => "revoked",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "active" => Some(Self::Active),
            "suspended" => Some(Self::Suspended),
            "revoked" => Some(Self::Revoked),
            _ => None,
        }
    }
}

/// A status transition an administrator can ask for. The allowed sources mirror the
/// `terminals_guard` trigger of migration 20261109150100.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusChange {
    Block,
    Unblock,
    Revoke,
}

impl StatusChange {
    pub fn target(self) -> TerminalStatus {
        match self {
            Self::Block => TerminalStatus::Suspended,
            Self::Unblock => TerminalStatus::Active,
            Self::Revoke => TerminalStatus::Revoked,
        }
    }

    pub fn sources(self) -> &'static [TerminalStatus] {
        match self {
            Self::Block => &[TerminalStatus::Active],
            Self::Unblock => &[TerminalStatus::Suspended],
            Self::Revoke => &[TerminalStatus::Active, TerminalStatus::Suspended],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Unblock => "unblock",
            Self::Revoke => "revoke",
        }
    }
}

/// A terminal as the admin API shows it. The fingerprint is public information (a hash of a
/// public certificate), not a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalEntry {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub certificate_fingerprint: String,
    pub status: TerminalStatus,
    pub can_enroll: bool,
    pub created_at_unix: i64,
}

/// A validated registration request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTerminal {
    tenant_id: Uuid,
    name: String,
    certificate_fingerprint: String,
    can_enroll: bool,
}

impl NewTerminal {
    pub const MAX_NAME_CHARACTERS: usize = 120;

    pub const FINGERPRINT_HEX_LEN: usize = 64;

    /// Refuses a name outside 1 to 120 characters and a fingerprint that is not 64 lower-case
    /// hex characters (the form `cargo xtask pki terminal` prints).
    pub fn new(
        tenant_id: Uuid,
        name: &str,
        certificate_fingerprint: &str,
        can_enroll: bool,
    ) -> Result<Self, StoreError> {
        let characters = name.chars().count();

        if characters == 0
            || characters > Self::MAX_NAME_CHARACTERS
            || name.chars().any(char::is_control)
        {
            return Err(StoreError::Invalid(
                "terminal name must have 1 to 120 printable characters",
            ));
        }

        if certificate_fingerprint.len() != Self::FINGERPRINT_HEX_LEN
            || !certificate_fingerprint
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(StoreError::Invalid(
                "certificate fingerprint must be 64 lower-case hex characters",
            ));
        }

        Ok(Self {
            tenant_id,
            name: name.to_owned(),
            certificate_fingerprint: certificate_fingerprint.to_owned(),
            can_enroll,
        })
    }

    pub fn tenant_id(&self) -> Uuid {
        self.tenant_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn certificate_fingerprint(&self) -> &str {
        &self.certificate_fingerprint
    }

    pub fn can_enroll(&self) -> bool {
        self.can_enroll
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TerminalAdminError {
    #[error("the tenant does not exist")]
    UnknownTenant,
    #[error("a terminal with this certificate fingerprint is already registered")]
    DuplicateFingerprint,
    #[error("the terminal does not exist in this tenant")]
    NotFound,
    #[error("a terminal that is {from} cannot be asked to {change}")]
    InvalidTransition {
        from: &'static str,
        change: &'static str,
    },
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Register, list, block, unblock and revoke terminals. Every lookup names the tenant, so an
/// id of another tenant behaves as an unknown one.
#[async_trait]
pub trait TerminalAdmin: Send + Sync + 'static {
    /// Registers an active terminal.
    async fn register(
        &self,
        terminal: &NewTerminal,
    ) -> Result<TerminalEntry, TerminalAdminError>;

    /// The terminals of a tenant, oldest first, at most [`TERMINAL_LIST_LIMIT`].
    async fn list(
        &self,
        tenant_id: Uuid,
    ) -> Result<Vec<TerminalEntry>, StoreError>;

    async fn find(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
    ) -> Result<Option<TerminalEntry>, StoreError>;

    /// Applies a transition if the terminal is in one of its source states.
    async fn change_status(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
        change: StatusChange,
    ) -> Result<TerminalEntry, TerminalAdminError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;

    #[test]
    fn a_registration_needs_a_printable_name_and_a_lower_case_sha256_fingerprint() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let tenant = Uuid::new_v4();
        let good = "0123456789abcdef".repeat(4);

        assert!(NewTerminal::new(tenant, "till 1", &good, true).is_ok());
        assert!(NewTerminal::new(tenant, &"x".repeat(120), &good, false).is_ok());

        for name in [
            "",
            "line
break",
            &"x".repeat(121),
        ] {
            assert!(
                NewTerminal::new(tenant, name, &good, false).is_err(),
                "{name:?}"
            );
        }

        for fingerprint in [
            "",
            "abc",
            &good.to_uppercase(),
            &format!("{good}0"),
            &"g".repeat(64),
        ] {
            assert!(NewTerminal::new(tenant, "till", fingerprint, false).is_err());
        }
    }

    #[test]
    fn a_revoked_terminal_is_the_source_of_no_change() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for change in [
            StatusChange::Block,
            StatusChange::Unblock,
            StatusChange::Revoke,
        ] {
            assert!(!change.sources().contains(&TerminalStatus::Revoked));
        }

        assert_eq!(StatusChange::Block.target(), TerminalStatus::Suspended);
        assert_eq!(StatusChange::Unblock.target(), TerminalStatus::Active);
        assert_eq!(StatusChange::Revoke.target(), TerminalStatus::Revoked);
        assert_eq!(
            TerminalStatus::parse("suspended"),
            Some(TerminalStatus::Suspended)
        );
        assert_eq!(TerminalStatus::parse("blocked"), None);
    }
}
