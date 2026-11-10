use crate::ClientCertFingerprint;
use crate::SERVICE;
use crate::admin::error::AdminError;
use crate::admin::error::AdminErrorKind;
use crate::admin::json::RegisterTerminalJson;
use crate::admin::json::TerminalJson;
use crate::admin::json::TerminalListJson;
use crate::admin::operator::OperatorId;
use crate::admin::operator::OperatorRegistry;
use crate::audit::AuditPublisher;
use crate::guard::RateLimiter;
use crate::service::Clock;
use facepay_proto::facepay::audit::v1::AuditEvent;
use facepay_proto::facepay::audit::v1::EventKind;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_store::NewTerminal;
use facepay_store::StatusChange;
use facepay_store::StoreError;
use facepay_store::TerminalAdmin;
use facepay_store::TerminalAdminError;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use uuid::Uuid;

/// An action an operator can ask for. Its name is the first word of the audit reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Register,
    List,
    Show,
    Change(StatusChange),
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Self::Register => "TERMINAL_REGISTER",
            Self::List => "TERMINAL_LIST",
            Self::Show => "TERMINAL_SHOW",
            Self::Change(StatusChange::Block) => "TERMINAL_BLOCK",
            Self::Change(StatusChange::Unblock) => "TERMINAL_UNBLOCK",
            Self::Change(StatusChange::Revoke) => "TERMINAL_REVOKE",
        }
    }
}

/// What an audit reason says about the target, in fixed `key=value` form after the operator.
#[derive(Debug, Default, Clone)]
struct Target {
    terminal: Option<Uuid>,
    fingerprint: Option<String>,
}

impl Target {
    fn of(entry: &facepay_store::TerminalEntry) -> Self {
        Self {
            terminal: Some(entry.id),
            fingerprint: Some(entry.certificate_fingerprint.clone()),
        }
    }
}

/// The admin API's logic: identify the operator, rate-limit, audit before and after, call the
/// terminal registry. It knows nothing of HTTP or TLS.
pub struct AdminService {
    terminals: Arc<dyn TerminalAdmin>,
    audit: AuditPublisher,
    operators: OperatorRegistry,
    limiter: RateLimiter,
    clock: Clock,
    request_timeout: Duration,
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
    pub(crate) fn new(
        terminals: Arc<dyn TerminalAdmin>,
        audit: AuditPublisher,
        operators: OperatorRegistry,
        limiter: RateLimiter,
        clock: Clock,
        request_timeout: Duration,
    ) -> Self {
        Self {
            terminals,
            audit,
            operators,
            limiter,
            clock,
            request_timeout,
        }
    }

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
        let fingerprint =
            fingerprint.ok_or_else(|| AdminError::new(AdminErrorKind::Unauthenticated, &text))?;
        let Some(operator) = self.operators.operator(fingerprint) else {
            self.deny(
                request_id,
                &format!("ADMIN_OPERATOR_UNKNOWN fp={}", Self::prefix(&fingerprint.0)),
            )
            .await;

            return Err(AdminError::new(AdminErrorKind::OperatorUnknown, &text));
        };

        if let Err(error) = self.limiter.check(operator.limiter_key(), Instant::now()) {
            self.deny(request_id, &format!("ADMIN_RATE_LIMITED op={operator}"))
                .await;

            let wait = error.problem().retry_after_seconds.unwrap_or(1);

            return Err(AdminError::new(AdminErrorKind::RateLimited, &text).retry_after(wait));
        }

        Ok(operator.clone())
    }

    /// Registers a terminal: refuses a malformed body, stores the intent, registers, stores
    /// the result.
    #[tracing::instrument(skip_all, fields(request_id = %request_id, operator = %operator, tenant_id = %tenant_id))]
    pub(crate) async fn register(
        &self,
        operator: &OperatorId,
        request_id: Uuid,
        tenant_id: Uuid,
        body: &[u8],
    ) -> Result<TerminalJson, AdminError> {
        let text = request_id.to_string();
        let started = Instant::now();
        let request: RegisterTerminalJson = match serde_json::from_slice(body) {
            Ok(request) => request,
            Err(_) => return Err(self.invalid(operator, request_id, tenant_id).await),
        };
        let Ok(new) = NewTerminal::new(
            tenant_id,
            &request.name,
            &request.certificate_fingerprint,
            request.can_enroll,
        ) else {
            return Err(self.invalid(operator, request_id, tenant_id).await);
        };
        let target = Target {
            terminal: None,
            fingerprint: Some(request.certificate_fingerprint.clone()),
        };

        self.require(
            Action::Register,
            operator,
            request_id,
            tenant_id,
            &target,
            started,
        )
        .await?;

        let outcome = self.terminals.register(&new).await;

        match outcome {
            Ok(entry) => {
                self.record(
                    Action::Register,
                    "DONE",
                    operator,
                    request_id,
                    tenant_id,
                    &Target::of(&entry),
                    started,
                )
                .await;

                Ok(TerminalJson::from(&entry))
            }
            Err(error) => {
                let kind = Self::kind_of(&error);

                self.record(
                    Action::Register,
                    &format!("FAILED_{}", kind.code().to_uppercase()),
                    operator,
                    request_id,
                    tenant_id,
                    &target,
                    started,
                )
                .await;

                Err(AdminError::new(kind, &text))
            }
        }
    }

    /// Lists the terminals of a tenant. The listing is audited before it is read.
    #[tracing::instrument(skip_all, fields(request_id = %request_id, operator = %operator, tenant_id = %tenant_id))]
    pub(crate) async fn list(
        &self,
        operator: &OperatorId,
        request_id: Uuid,
        tenant_id: Uuid,
    ) -> Result<TerminalListJson, AdminError> {
        let started = Instant::now();

        self.require(
            Action::List,
            operator,
            request_id,
            tenant_id,
            &Target::default(),
            started,
        )
        .await?;

        let found = self.terminals.list(tenant_id).await.map_err(|error| {
            tracing::error!(%error, "terminal listing failed");

            AdminError::new(
                AdminErrorKind::TemporarilyUnavailable,
                &request_id.to_string(),
            )
        })?;

        Ok(TerminalListJson {
            terminals: found.iter().map(TerminalJson::from).collect(),
        })
    }

    /// One terminal, audited before it is read.
    #[tracing::instrument(skip_all, fields(request_id = %request_id, operator = %operator, terminal_id = %terminal_id))]
    pub(crate) async fn show(
        &self,
        operator: &OperatorId,
        request_id: Uuid,
        tenant_id: Uuid,
        terminal_id: Uuid,
    ) -> Result<TerminalJson, AdminError> {
        let started = Instant::now();
        let entry = self
            .existing(operator, request_id, tenant_id, terminal_id)
            .await?;

        self.require(
            Action::Show,
            operator,
            request_id,
            tenant_id,
            &Target::of(&entry),
            started,
        )
        .await?;

        Ok(TerminalJson::from(&entry))
    }

    /// Blocks, unblocks or revokes a terminal. The intent is stored first and the change is
    /// made only if it was; the result is stored afterwards (durably: the change has happened).
    #[tracing::instrument(skip_all, fields(request_id = %request_id, operator = %operator, terminal_id = %terminal_id, change = change.name()))]
    pub(crate) async fn change(
        &self,
        operator: &OperatorId,
        request_id: Uuid,
        tenant_id: Uuid,
        terminal_id: Uuid,
        change: StatusChange,
    ) -> Result<TerminalJson, AdminError> {
        let text = request_id.to_string();
        let started = Instant::now();
        let entry = self
            .existing(operator, request_id, tenant_id, terminal_id)
            .await?;
        let target = Target::of(&entry);
        let action = Action::Change(change);

        self.require(action, operator, request_id, tenant_id, &target, started)
            .await?;

        match self
            .terminals
            .change_status(tenant_id, terminal_id, change)
            .await
        {
            Ok(changed) => {
                self.record(
                    action, "DONE", operator, request_id, tenant_id, &target, started,
                )
                .await;

                Ok(TerminalJson::from(&changed))
            }
            Err(error) => {
                let kind = Self::kind_of(&error);

                self.record(
                    action,
                    &format!("FAILED_{}", kind.code().to_uppercase()),
                    operator,
                    request_id,
                    tenant_id,
                    &target,
                    started,
                )
                .await;

                Err(AdminError::new(kind, &text))
            }
        }
    }

    /// The terminal, or a refusal audited best-effort: an id that does not exist in this
    /// tenant.
    async fn existing(
        &self,
        operator: &OperatorId,
        request_id: Uuid,
        tenant_id: Uuid,
        terminal_id: Uuid,
    ) -> Result<facepay_store::TerminalEntry, AdminError> {
        let text = request_id.to_string();

        match self.terminals.find(tenant_id, terminal_id).await {
            Ok(Some(entry)) => Ok(entry),
            Ok(None) => {
                let event = self.event(
                    EventKind::AccessDenied,
                    request_id,
                    Some(tenant_id),
                    Some(terminal_id),
                    format!("ADMIN_TERMINAL_NOT_FOUND op={operator} terminal={terminal_id}"),
                );

                self.audit.best_effort(event, Instant::now(), None).await;

                Err(AdminError::new(AdminErrorKind::NotFound, &text))
            }
            Err(error) => {
                tracing::error!(%error, "terminal lookup failed");

                Err(AdminError::new(
                    AdminErrorKind::TemporarilyUnavailable,
                    &text,
                ))
            }
        }
    }

    /// Stores the intent of an action before it is carried out. When the event cannot be
    /// stored the action is refused: no administration without a trace.
    async fn require(
        &self,
        action: Action,
        operator: &OperatorId,
        request_id: Uuid,
        tenant_id: Uuid,
        target: &Target,
        started: Instant,
    ) -> Result<(), AdminError> {
        let event = self.event(
            EventKind::TerminalAdmin,
            request_id,
            Some(tenant_id),
            target.terminal,
            Self::reason(action, "REQUESTED", operator, target),
        );

        self.audit
            .required(event, started, Some("requested"))
            .await
            .map_err(|_| {
                AdminError::new(
                    AdminErrorKind::TemporarilyUnavailable,
                    &request_id.to_string(),
                )
            })
    }

    /// Stores the result of an action that has already happened or failed.
    #[allow(clippy::too_many_arguments)]
    async fn record(
        &self,
        action: Action,
        step: &str,
        operator: &OperatorId,
        request_id: Uuid,
        tenant_id: Uuid,
        target: &Target,
        started: Instant,
    ) {
        let event = self.event(
            EventKind::TerminalAdmin,
            request_id,
            Some(tenant_id),
            target.terminal,
            Self::reason(action, step, operator, target),
        );

        self.audit.durable(event, started, Some("result")).await;
    }

    async fn invalid(
        &self,
        operator: &OperatorId,
        request_id: Uuid,
        tenant_id: Uuid,
    ) -> AdminError {
        let event = self.event(
            EventKind::AccessDenied,
            request_id,
            Some(tenant_id),
            None,
            format!("ADMIN_INVALID_REQUEST op={operator}"),
        );

        self.audit.best_effort(event, Instant::now(), None).await;

        AdminError::new(AdminErrorKind::InvalidRequest, &request_id.to_string())
    }

    async fn deny(
        &self,
        request_id: Uuid,
        reason: &str,
    ) {
        let event = self.event(
            EventKind::AccessDenied,
            request_id,
            None,
            None,
            reason.to_owned(),
        );

        self.audit.best_effort(event, Instant::now(), None).await;
    }

    fn event(
        &self,
        kind: EventKind,
        request_id: Uuid,
        tenant_id: Option<Uuid>,
        terminal_id: Option<Uuid>,
        reason: String,
    ) -> AuditEvent {
        AuditEvent {
            envelope: Some(Envelope::new(&request_id.to_string(), SERVICE)),
            kind: kind as i32,
            occurred_at: Some(facepay_proto::Timestamp {
                seconds: (self.clock)(),
                nanos: 0,
            }),
            tenant_id: tenant_id.map(|id| id.to_string()).unwrap_or_default(),
            terminal_id: terminal_id.map(|id| id.to_string()).unwrap_or_default(),
            reason,
            ..AuditEvent::default()
        }
    }

    /// `<ACTION>_<STEP> op=<operator> [terminal=<uuid>] [fp=<12 hex>]`: fixed order, single
    /// spaces, no value that can contain a space. The fingerprint is cut to a prefix: enough
    /// to find the certificate, not the whole hash.
    fn reason(
        action: Action,
        step: &str,
        operator: &OperatorId,
        target: &Target,
    ) -> String {
        let mut reason = format!("{}_{step} op={operator}", action.name());

        if let Some(terminal) = target.terminal {
            reason.push_str(&format!(" terminal={terminal}"));
        }

        if let Some(fingerprint) = &target.fingerprint {
            reason.push_str(&format!(" fp={}", Self::prefix(fingerprint)));
        }

        reason
    }

    fn prefix(fingerprint: &str) -> String {
        fingerprint.chars().take(12).collect()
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
