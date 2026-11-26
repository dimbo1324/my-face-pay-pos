use facepay_store::TerminalEntry;
use facepay_store::TerminalStatus;
use serde::Deserialize;
use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

/// Maximum length of an operator-supplied reason, in Unicode scalar values after trimming.
const MAX_REASON_CHARS: usize = 160;

/// A validated operator reason, already sanitized for the space-delimited `key=value` audit
/// trail. Whitespace runs become `_` and `=` / `"` are stripped so parsing stays unambiguous.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OperatorNote {
    sanitized: String,
}

impl OperatorNote {
    /// Checks `raw` (no control characters, trimmed length 1..=160) and returns its sanitized
    /// audit form.
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        if raw.chars().any(char::is_control) {
            return None;
        }

        let trimmed = raw.trim();
        let count = trimmed.chars().count();

        if !(1..=MAX_REASON_CHARS).contains(&count) {
            return None;
        }

        let sanitized = trimmed
            .split_whitespace()
            .map(|word| {
                word.chars()
                    .filter(|ch| *ch != '=' && *ch != '"')
                    .collect::<String>()
            })
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join("_");

        Some(Self { sanitized })
    }

    pub(crate) fn parse_optional(raw: Option<&str>) -> Result<Option<Self>, ()> {
        match raw {
            Some(text) => Self::parse(text).map(Some).ok_or(()),
            None => Ok(None),
        }
    }

    pub(crate) fn as_audit_value(&self) -> Option<&str> {
        (!self.sanitized.is_empty()).then_some(self.sanitized.as_str())
    }
}

/// `POST /admin/v1/tenants/{tenantId}/terminals`. Carries the label, certificate fingerprint,
/// enrollment permission, optional operator reason, and optional Android Hardware Key Attestation
/// PEM chain + challenge (required when `admin.require_hardware_attestation` is enabled).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RegisterTerminalJson {
    pub name: String,
    pub certificate_fingerprint: String,
    #[serde(default)]
    pub can_enroll: bool,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub attestation_chain_pem: Option<String>,
    #[serde(default)]
    pub attestation_challenge: Option<String>,
}

/// Optional body carrying an operator reason for `block`, `unblock`, `revoke` and `erase`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ActionReasonJson {
    #[serde(default)]
    pub reason: Option<String>,
}

impl ActionReasonJson {
    /// Parses an empty body as `Ok(None)`; a non-empty body must be valid JSON with a valid
    /// optional `reason`.
    pub(crate) fn parse_body(body: &[u8]) -> Result<Option<OperatorNote>, ()> {
        if body.is_empty() {
            return Ok(None);
        }

        let parsed: Self = serde_json::from_slice(body).map_err(|_| ())?;

        OperatorNote::parse_optional(parsed.reason.as_deref())
    }
}

/// Optional body for `POST /admin/v1/tenants/{tenantId}/payments/{paymentId}/void`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct VoidPaymentJson {
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub terminal_id: Option<String>,
}

impl VoidPaymentJson {
    /// Parses an empty body as `(None, None)`; a non-empty body must carry only valid fields.
    pub(crate) fn parse_body(body: &[u8]) -> Result<(Option<OperatorNote>, Option<Uuid>), ()> {
        if body.is_empty() {
            return Ok((None, None));
        }

        let parsed: Self = serde_json::from_slice(body).map_err(|_| ())?;
        let note = OperatorNote::parse_optional(parsed.reason.as_deref())?;
        let terminal_id = match parsed.terminal_id.as_deref() {
            Some(text) => Some(Uuid::parse_str(text).map_err(|_| ())?),
            None => None,
        };

        Ok((note, terminal_id))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TerminalJson {
    pub id: String,
    pub tenant_id: String,
    pub name: String,
    pub certificate_fingerprint: String,
    pub status: &'static str,
    pub can_enroll: bool,
    pub created_at: String,
}

impl From<&TerminalEntry> for TerminalJson {
    fn from(entry: &TerminalEntry) -> Self {
        Self {
            id: entry.id.to_string(),
            tenant_id: entry.tenant_id.to_string(),
            name: entry.name.clone(),
            certificate_fingerprint: entry.certificate_fingerprint.clone(),
            status: match entry.status {
                TerminalStatus::Active => "active",
                TerminalStatus::Suspended => "blocked",
                TerminalStatus::Revoked => "revoked",
            },
            can_enroll: entry.can_enroll,
            created_at: OffsetDateTime::from_unix_timestamp(entry.created_at_unix)
                .ok()
                .and_then(|moment| moment.format(&Rfc3339).ok())
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct TerminalListJson {
    pub terminals: Vec<TerminalJson>,
}

/// Pseudonymous user presence response; never carries a display name or biometric data.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminUserJson {
    pub user_id: String,
    pub tenant_id: String,
    pub status: &'static str,
}

/// Result of an operator-initiated biometric erasure via `identity-service`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EraseUserResultJson {
    pub user_id: String,
    pub tenant_id: String,
    pub erased: bool,
    pub templates_revoked: u32,
}

/// Payment status as answered by `payment-adapter`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminPaymentJson {
    pub payment_id: String,
    pub tenant_id: String,
    pub status: &'static str,
    pub amount_minor: i64,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processor_reference: Option<String>,
}

/// Result of an operator-initiated payment void via `payment-adapter`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminVoidResultJson {
    pub payment_id: String,
    pub tenant_id: String,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}
