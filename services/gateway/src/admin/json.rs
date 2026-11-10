use facepay_store::TerminalEntry;
use facepay_store::TerminalStatus;
use serde::Deserialize;
use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// `POST /admin/v1/tenants/{tenantId}/terminals`. Only what the schema has: the label, the
/// certificate fingerprint and the enrollment permission.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RegisterTerminalJson {
    pub name: String,
    pub certificate_fingerprint: String,
    #[serde(default)]
    pub can_enroll: bool,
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
