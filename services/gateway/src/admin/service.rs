use crate::ClientCertFingerprint;
use crate::admin::error::AdminError;
use crate::admin::error::AdminErrorKind;
use crate::admin::json::ActionReasonJson;
use crate::admin::json::OperatorNote;
use crate::admin::json::RegisterTerminalJson;
use crate::admin::json::TerminalJson;
use crate::admin::json::TerminalListJson;
use crate::admin::operations::Action;
use crate::admin::operator::OperatorRegistry;
use crate::audit::AuditPublisher;
use crate::guard::RateLimiter;
use crate::operator_id::OperatorId;
use crate::problem::ProblemKind;
use crate::service::Clock;
use crate::shared::ADMIN_STEP_DONE;
use crate::shared::ADMIN_STEP_REQUESTED;
use crate::shared::RATE_LIMIT_WINDOW;
use crate::shared::audit_event_base;
use crate::shared::fingerprint_prefix;
use facepay_messaging::Bus;
use facepay_platform::AndroidKeyAttestationVerifier;
use facepay_platform::CertFingerprint;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_store::Directory;
use facepay_store::NewTerminal;
use facepay_store::StatusChange;
use facepay_store::StoreError;
use facepay_store::TerminalAdmin;
use facepay_store::TerminalAdminError;
use facepay_store::TerminalEntry;
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use uuid::Uuid;

/// Android Keystore accepts an attestation challenge of at most 128 bytes; an empty one binds
/// the attestation to nothing.
const ATTESTATION_CHALLENGE_BYTES: std::ops::RangeInclusive<usize> = 1..=128;

/// What an audit event says about the target: the tenant, the terminal/user/payment once
/// known, the certificate fingerprint prefix and any validated operator note.
#[derive(Debug, Default, Clone)]
pub(super) struct Target {
    pub(super) tenant: Option<Uuid>,
    pub(super) terminal: Option<Uuid>,
    pub(super) fingerprint: Option<String>,
    pub(super) user: Option<Uuid>,
    pub(super) user_column: bool,
    pub(super) payment: Option<Uuid>,
    pub(super) note: Option<OperatorNote>,
}

impl Target {
    pub(super) fn tenant(tenant_id: Uuid) -> Self {
        Self {
            tenant: Some(tenant_id),
            ..Self::default()
        }
    }

    pub(super) fn of(entry: &TerminalEntry) -> Self {
        Self {
            tenant: Some(entry.tenant_id),
            terminal: Some(entry.id),
            fingerprint: Some(entry.certificate_fingerprint.clone()),
            ..Self::default()
        }
    }

    pub(super) fn user_lookup(
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Self {
        Self {
            tenant: Some(tenant_id),
            user: Some(user_id),
            user_column: false,
            ..Self::default()
        }
    }

    pub(super) fn user_erasure(
        tenant_id: Uuid,
        user_id: Uuid,
        note: Option<OperatorNote>,
    ) -> Self {
        Self {
            tenant: Some(tenant_id),
            user: Some(user_id),
            user_column: true,
            note,
            ..Self::default()
        }
    }

    pub(super) fn payment(
        tenant_id: Uuid,
        payment_id: Uuid,
        note: Option<OperatorNote>,
    ) -> Self {
        Self {
            tenant: Some(tenant_id),
            payment: Some(payment_id),
            note,
            ..Self::default()
        }
    }

    pub(super) fn with_note(
        mut self,
        note: Option<OperatorNote>,
    ) -> Self {
        self.note = note;
        self
    }
}

/// Who asks, for which request and which tenant: the facts every step of a call shares.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Call<'a> {
    pub operator: &'a OperatorId,
    pub request_id: Uuid,
    pub tenant_id: Uuid,
    pub(super) started: Instant,
}

impl<'a> Call<'a> {
    pub(crate) fn new(
        operator: &'a OperatorId,
        request_id: Uuid,
        tenant_id: Uuid,
    ) -> Self {
        Self {
            operator,
            request_id,
            tenant_id,
            started: Instant::now(),
        }
    }

    pub(super) fn error(
        &self,
        kind: AdminErrorKind,
    ) -> AdminError {
        AdminError::new(kind).for_request(&self.request_id.to_string())
    }
}

/// Everything an [`AdminService`] is built from.
pub(crate) struct AdminParts {
    pub terminals: Arc<dyn TerminalAdmin>,
    pub directory: Arc<dyn Directory>,
    pub bus: Bus,
    pub payment_bus: Bus,
    pub audit: AuditPublisher,
    pub operators: OperatorRegistry,
    pub limiter: RateLimiter<OperatorId>,
    pub clock: Clock,
    pub request_timeout: Duration,
}

/// The admin API's logic: identify the operator, rate-limit, audit before and after, call the
/// terminal registry and backend services. It knows nothing of HTTP or TLS.
pub struct AdminService {
    terminals: Arc<dyn TerminalAdmin>,
    pub(super) directory: Arc<dyn Directory>,
    pub(super) bus: Bus,
    pub(super) payment_bus: Bus,
    audit: AuditPublisher,
    operators: OperatorRegistry,
    limiter: RateLimiter<OperatorId>,
    unknown_limiter: RateLimiter<String>,
    clock: Clock,
    request_timeout: Duration,
    attestation: Option<Arc<AndroidKeyAttestationVerifier>>,
}

impl std::fmt::Debug for AdminService {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("AdminService")
    }
}

impl AdminService {
    pub(crate) fn new(parts: AdminParts) -> Self {
        Self {
            terminals: parts.terminals,
            directory: parts.directory,
            bus: parts.bus,
            payment_bus: parts.payment_bus,
            audit: parts.audit,
            operators: parts.operators,
            limiter: parts.limiter,
            unknown_limiter: RateLimiter::new(Self::UNKNOWN_AUDITS_PER_WINDOW, RATE_LIMIT_WINDOW),
            clock: parts.clock,
            request_timeout: parts.request_timeout,
            attestation: None,
        }
    }

    /// Requires Android Hardware Key Attestation on terminal registration using `verifier`.
    #[must_use]
    pub(crate) fn with_attestation(
        mut self,
        verifier: Option<AndroidKeyAttestationVerifier>,
    ) -> Self {
        self.attestation = verifier.map(Arc::new);
        self
    }

    /// How many `ADMIN_OPERATOR_UNKNOWN` events one certificate may write per minute: the
    /// rest are refused without an audit row, so a certificate no operator owns cannot flood
    /// the chain.
    const UNKNOWN_AUDITS_PER_WINDOW: u32 = 3;

    pub(crate) fn request_timeout(&self) -> Duration {
        self.request_timeout
    }

    /// The operator of the verified client certificate. A certificate no operator owns, and
    /// an operator over the rate limit, are refused and audited best-effort as
    /// `ACCESS_DENIED`.
    #[tracing::instrument(skip_all, fields(request_id = %request_id))]
    pub(crate) async fn admit(
        &self,
        fingerprint: Option<&ClientCertFingerprint>,
        request_id: Uuid,
    ) -> Result<OperatorId, AdminError> {
        let text = request_id.to_string();
        let fingerprint = fingerprint.ok_or_else(|| {
            tracing::warn!(request_id = %request_id, "admin request missing client certificate");

            AdminError::new(AdminErrorKind::Unauthenticated).for_request(&text)
        })?;
        let Some(operator) = self.operators.operator(fingerprint) else {
            let prefix = fingerprint_prefix(&fingerprint.0);

            if self
                .unknown_limiter
                .check(fingerprint.0.clone(), Instant::now())
                .is_ok()
            {
                tracing::warn!(
                    request_id = %request_id,
                    fingerprint = prefix,
                    "unknown admin certificate refused"
                );
                self.deny(request_id, &format!("ADMIN_OPERATOR_UNKNOWN fp={prefix}"))
                    .await;
            } else {
                tracing::warn!(
                    request_id = %request_id,
                    fingerprint = prefix,
                    "unknown admin certificate over its audit limit; the refusal is not audited"
                );
            }

            return Err(AdminError::new(AdminErrorKind::OperatorUnknown).for_request(&text));
        };

        if let Err(wait) = self.limiter.check(operator.clone(), Instant::now()) {
            tracing::warn!(
                request_id = %request_id,
                operator_id = %operator,
                retry_after_seconds = wait,
                "admin operator rate limit exceeded"
            );
            self.deny(request_id, &format!("ADMIN_RATE_LIMITED op={operator}"))
                .await;

            return Err(AdminError::new(AdminErrorKind::RateLimited)
                .for_request(&text)
                .retry_after(wait));
        }

        Ok(operator.clone())
    }

    /// Registers a terminal: refuses a malformed body, stores the intent, registers, stores
    /// the result.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %call.request_id,
            operator_id = %call.operator,
            tenant_id = %call.tenant_id,
        )
    )]
    pub(crate) async fn register(
        &self,
        call: &Call<'_>,
        body: &[u8],
    ) -> Result<TerminalJson, AdminError> {
        let Ok(request) = serde_json::from_slice::<RegisterTerminalJson>(body) else {
            return Err(self.invalid(call).await);
        };
        let Ok(note) = OperatorNote::parse_optional(request.reason.as_deref()) else {
            return Err(self.invalid(call).await);
        };
        let Ok(new) = NewTerminal::new(
            call.tenant_id,
            &request.name,
            &request.certificate_fingerprint,
            request.can_enroll,
        ) else {
            return Err(self.invalid(call).await);
        };

        if let Some(verifier) = &self.attestation {
            let (Some(chain_pem), Some(challenge)) = (
                request.attestation_chain_pem.as_deref(),
                request
                    .attestation_challenge
                    .as_deref()
                    .filter(|challenge| ATTESTATION_CHALLENGE_BYTES.contains(&challenge.len())),
            ) else {
                tracing::warn!(
                    request_id = %call.request_id,
                    operator_id = %call.operator,
                    "terminal registration missing required hardware attestation"
                );
                self.deny(call.request_id, "ADMIN_ATTESTATION_MISSING")
                    .await;

                return Err(call.error(AdminErrorKind::AttestationFailed));
            };
            let Ok(expected_fp) = CertFingerprint::parse(&request.certificate_fingerprint) else {
                return Err(self.invalid(call).await);
            };

            if let Err(error) =
                verifier.verify_pem_chain(chain_pem, &expected_fp, challenge.as_bytes())
            {
                tracing::warn!(
                    request_id = %call.request_id,
                    operator_id = %call.operator,
                    %error,
                    "terminal hardware attestation verification failed"
                );
                self.deny(call.request_id, "ADMIN_ATTESTATION_FAILED").await;

                return Err(call.error(AdminErrorKind::AttestationFailed));
            }
        }

        let target = Target {
            fingerprint: Some(request.certificate_fingerprint.clone()),
            note: note.clone(),
            ..Target::tenant(call.tenant_id)
        };

        self.require(Action::Register, call, &target).await?;

        match self.terminals.register(&new).await {
            Ok(entry) => {
                self.record(
                    Action::Register,
                    ADMIN_STEP_DONE,
                    call,
                    &Target::of(&entry).with_note(note),
                )
                .await;
                Self::log_outcome(call, Action::Register, "done", false);

                Ok(TerminalJson::from(&entry))
            }
            Err(error) => Err(self.failed(Action::Register, call, &target, &error).await),
        }
    }

    /// Lists the terminals of a tenant. The listing is audited before it is read.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %call.request_id,
            operator_id = %call.operator,
            tenant_id = %call.tenant_id,
        )
    )]
    pub(crate) async fn list(
        &self,
        call: &Call<'_>,
    ) -> Result<TerminalListJson, AdminError> {
        self.require(Action::List, call, &Target::tenant(call.tenant_id))
            .await?;

        let found = self.terminals.list(call.tenant_id).await.map_err(|error| {
            tracing::error!(%error, "terminal listing failed");
            Self::log_outcome(call, Action::List, "unavailable", true);

            call.error(AdminErrorKind::TemporarilyUnavailable)
        })?;

        Self::log_outcome(call, Action::List, "done", false);

        Ok(TerminalListJson {
            terminals: found.iter().map(TerminalJson::from).collect(),
        })
    }

    /// One terminal, audited before it is read.
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %call.request_id,
            operator_id = %call.operator,
            tenant_id = %call.tenant_id,
            terminal_id = %terminal_id,
        )
    )]
    pub(crate) async fn show(
        &self,
        call: &Call<'_>,
        terminal_id: Uuid,
    ) -> Result<TerminalJson, AdminError> {
        let entry = self.existing(call, terminal_id).await?;

        self.require(Action::Show, call, &Target::of(&entry))
            .await?;
        Self::log_outcome(call, Action::Show, "done", false);

        Ok(TerminalJson::from(&entry))
    }

    /// Blocks, unblocks or revokes a terminal. The intent is stored first and the change is
    /// made only if it was; the result is stored afterwards (durably: the change has happened).
    #[tracing::instrument(
        skip_all,
        fields(
            request_id = %call.request_id,
            operator_id = %call.operator,
            tenant_id = %call.tenant_id,
            terminal_id = %terminal_id,
            change = change.name(),
        )
    )]
    pub(crate) async fn change(
        &self,
        call: &Call<'_>,
        terminal_id: Uuid,
        change: StatusChange,
        body: &[u8],
    ) -> Result<TerminalJson, AdminError> {
        let Ok(note) = ActionReasonJson::parse_body(body) else {
            return Err(self.invalid(call).await);
        };
        let entry = self.existing(call, terminal_id).await?;
        let target = Target::of(&entry).with_note(note);
        let action = Action::Change(change);

        self.require(action, call, &target).await?;

        match self
            .terminals
            .change_status(call.tenant_id, terminal_id, change)
            .await
        {
            Ok(changed) => {
                self.record(action, ADMIN_STEP_DONE, call, &target).await;
                Self::log_outcome(call, action, "done", false);

                Ok(TerminalJson::from(&changed))
            }
            Err(error) => Err(self.failed(action, call, &target, &error).await),
        }
    }

    /// The terminal, or a refusal audited best-effort: an id that does not exist in this
    /// tenant.
    async fn existing(
        &self,
        call: &Call<'_>,
        terminal_id: Uuid,
    ) -> Result<TerminalEntry, AdminError> {
        match self.terminals.find(call.tenant_id, terminal_id).await {
            Ok(Some(entry)) => Ok(entry),
            Ok(None) => {
                // The terminal is named in the reason only: it was just found not to exist,
                // and an audit row that references it is refused by the table.
                let event = self.event(
                    EventKind::AccessDenied,
                    call.request_id,
                    &Target::tenant(call.tenant_id),
                    format!(
                        "ADMIN_TERMINAL_NOT_FOUND op={} terminal={terminal_id}",
                        call.operator
                    ),
                );

                self.audit.best_effort(event, Instant::now(), None).await;

                Err(call.error(AdminErrorKind::NotFound))
            }
            Err(error) => {
                tracing::error!(%error, "terminal lookup failed");

                Err(call.error(AdminErrorKind::TemporarilyUnavailable))
            }
        }
    }

    /// Stores the intent of an action before it is carried out. When the event cannot be
    /// stored the action is refused: no administration without a trace.
    pub(super) async fn require(
        &self,
        action: Action,
        call: &Call<'_>,
        target: &Target,
    ) -> Result<(), AdminError> {
        let event = self.event(
            action.event_kind(),
            call.request_id,
            target,
            Self::reason(action, ADMIN_STEP_REQUESTED, call.operator, target),
        );

        self.audit
            .required(event, call.started, Some("requested"))
            .await
            .map_err(|_| call.error(AdminErrorKind::TemporarilyUnavailable))
    }

    /// Stores the result of an action that has already happened or failed.
    pub(super) async fn record(
        &self,
        action: Action,
        step: &str,
        call: &Call<'_>,
        target: &Target,
    ) {
        let event = self.event(
            action.event_kind(),
            call.request_id,
            target,
            Self::reason(action, step, call.operator, target),
        );

        self.audit
            .durable(event, call.started, Some("result"))
            .await;
    }

    /// Stores the failed result of an action and turns the store's error into the answer.
    async fn failed(
        &self,
        action: Action,
        call: &Call<'_>,
        target: &Target,
        error: &TerminalAdminError,
    ) -> AdminError {
        let kind = Self::kind_of(error);

        self.record(
            action,
            &format!("FAILED_{}", kind.code().to_uppercase()),
            call,
            target,
        )
        .await;
        Self::log_outcome(call, action, kind.code(), true);

        call.error(kind)
    }

    pub(super) async fn invalid(
        &self,
        call: &Call<'_>,
    ) -> AdminError {
        let event = self.event(
            EventKind::AccessDenied,
            call.request_id,
            &Target::tenant(call.tenant_id),
            format!("ADMIN_INVALID_REQUEST op={}", call.operator),
        );

        self.audit.best_effort(event, Instant::now(), None).await;

        call.error(AdminErrorKind::InvalidRequest)
    }

    async fn deny(
        &self,
        request_id: Uuid,
        reason: &str,
    ) {
        let event = self.event(
            EventKind::AccessDenied,
            request_id,
            &Target::default(),
            reason.to_owned(),
        );

        self.audit.best_effort(event, Instant::now(), None).await;
    }

    fn event(
        &self,
        kind: EventKind,
        request_id: Uuid,
        target: &Target,
        reason: String,
    ) -> AuditEvent {
        let mut event = audit_event_base(
            &request_id.to_string(),
            kind,
            (self.clock)(),
            target.tenant,
            target.terminal,
        );

        if target.user_column {
            event.user_id = target.user.map(|id| id.to_string()).unwrap_or_default();
        }

        event.reason = reason;
        event
    }

    /// `<ACTION>_<STEP> op=<operator> [terminal=<uuid>] [fp=<12 hex>] [user=<uuid>]
    /// [payment=<uuid>] [note=<sanitized>]`: fixed order, single spaces, no value that can
    /// contain a space. The fingerprint is cut to a prefix: enough to find the certificate,
    /// not the whole hash.
    fn reason(
        action: Action,
        step: &str,
        operator: &OperatorId,
        target: &Target,
    ) -> String {
        let mut reason = format!("{}_{step} op={operator}", action.name());

        if let Some(terminal) = target.terminal {
            let _ = write!(reason, " terminal={terminal}");
        }

        if let Some(fingerprint) = &target.fingerprint {
            let _ = write!(reason, " fp={}", fingerprint_prefix(fingerprint));
        }

        if let Some(user) = target.user {
            let _ = write!(reason, " user={user}");
        }

        if let Some(payment) = target.payment {
            let _ = write!(reason, " payment={payment}");
        }

        if let Some(note) = target.note.as_ref().and_then(OperatorNote::as_audit_value) {
            let _ = write!(reason, " note={note}");
        }

        reason
    }

    fn kind_of(error: &TerminalAdminError) -> AdminErrorKind {
        match error {
            TerminalAdminError::UnknownTenant | TerminalAdminError::NotFound => {
                AdminErrorKind::NotFound
            }
            TerminalAdminError::DuplicateFingerprint => AdminErrorKind::DuplicateFingerprint,
            TerminalAdminError::InvalidTransition { .. } => AdminErrorKind::InvalidTransition,
            TerminalAdminError::Store(StoreError::Invalid(_)) => AdminErrorKind::InvalidRequest,
            TerminalAdminError::Store(error) => {
                tracing::error!(%error, "terminal administration failed");

                AdminErrorKind::TemporarilyUnavailable
            }
        }
    }
}
