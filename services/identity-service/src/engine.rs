use crate::SERVICE;
use crate::metrics::IdentityMetrics;
use crate::metrics::Operation;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::Envelope;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::ModelRef;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::identity::v1::EnrollRequest;
use facepay_proto::facepay::identity::v1::EnrollResponse;
use facepay_proto::facepay::identity::v1::EraseRequest;
use facepay_proto::facepay::identity::v1::EraseResponse;
use facepay_proto::facepay::identity::v1::IdentifyRequest;
use facepay_proto::facepay::identity::v1::IdentifyResponse;
use facepay_proto::facepay::identity::v1::Match;
use facepay_proto::facepay::identity::v1::RevokeRequest;
use facepay_proto::facepay::identity::v1::RevokeResponse;
use facepay_proto::facepay::identity::v1::revoke_request::Target;
use facepay_store::Directory;
use facepay_store::IndexedPoint;
use facepay_store::NewTemplate;
use facepay_store::StoreError;
use facepay_store::TemplateRecord;
use facepay_store::VectorHit;
use facepay_store::VectorIndex;
use facepay_store::collection_name;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Instant;
use tokio::sync::Mutex;
use uuid::Uuid;

const MIN_SIMILARITY_THRESHOLD: f32 = 0.0;
const MAX_SIMILARITY_THRESHOLD: f32 = 1.0;
const MAX_AMBIGUITY_MARGIN: f32 = 0.5;
const SEARCH_LIMIT_RANGE: RangeInclusive<u64> = 2..=100;

/// The model this deployment accepts, and the decision thresholds. Thresholds come from a
/// measured calibration (stage S8); there are no built-in defaults.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct IdentityConfig {
    pub model_id: String,
    pub model_version: String,
    pub dimension: u32,
    /// Minimum cosine similarity for a match.
    pub match_threshold: f32,
    /// A runner-up (another person) within this distance of the best score makes the
    /// result ambiguous.
    pub ambiguity_margin: f32,
    /// Similarity at which a new enrollment counts as a duplicate of an existing person.
    pub duplicate_threshold: f32,
    pub search_limit: u64,
}

/// A decision setting that would make the service say yes to the wrong person, or never say
/// anything but no.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("identity setting {0} is out of range")]
pub struct ConfigError(pub &'static str);

impl IdentityConfig {
    /// Refuses thresholds that cannot have come from a calibration: a threshold that is not a
    /// number, is not above zero or not below one would match anybody (or nobody). Call it
    /// before the service connects to anything.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let open_unit = |value: f32| {
            value.is_finite()
                && value > MIN_SIMILARITY_THRESHOLD
                && value < MAX_SIMILARITY_THRESHOLD
        };

        if !open_unit(self.match_threshold) {
            return Err(ConfigError("match_threshold"));
        }

        if !open_unit(self.duplicate_threshold) {
            return Err(ConfigError("duplicate_threshold"));
        }

        if !(self.ambiguity_margin.is_finite()
            && self.ambiguity_margin > MIN_SIMILARITY_THRESHOLD
            && self.ambiguity_margin <= MAX_AMBIGUITY_MARGIN)
        {
            return Err(ConfigError("ambiguity_margin"));
        }

        if !SEARCH_LIMIT_RANGE.contains(&self.search_limit) {
            return Err(ConfigError("search_limit"));
        }

        if self.dimension == 0 {
            return Err(ConfigError("dimension"));
        }

        Ok(())
    }

    fn accepts(
        &self,
        model: Option<&ModelRef>,
        vector_length: usize,
    ) -> bool {
        model.is_some_and(|model| {
            model.model_id == self.model_id
                && model.model_version == self.model_version
                && model.dimension == self.dimension
        }) && vector_length == self.dimension as usize
    }

    fn collection(&self) -> String {
        collection_name(&self.model_id, &self.model_version)
    }
}

/// Identification, enrollment, revocation and erasure over a [`Directory`] and a
/// [`VectorIndex`]. Every store failure is reported as `Unavailable`, never as a decision.
pub struct IdentityEngine {
    directory: Arc<dyn Directory>,
    index: Arc<dyn VectorIndex>,
    config: IdentityConfig,
    metrics: IdentityMetrics,
    /// Set once the configured collection has been verified or created, so enrollments do not
    /// pay a redundant network round-trip on every call.
    collection_ready: AtomicBool,
    /// Held from the duplicate search of an enrollment until its vector is stored, so two
    /// enrollments of one face (a retry racing its original, two terminals) cannot both find
    /// no duplicate. It covers one process; a second instance would need a shared lock.
    enrollments: Mutex<()>,
}

impl std::fmt::Debug for IdentityEngine {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter
            .debug_struct("IdentityEngine")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

fn parse(id: &str) -> Option<Uuid> {
    Uuid::parse_str(id).ok()
}

fn request_id(envelope: Option<&Envelope>) -> String {
    envelope.map_or_else(String::new, |e| e.request_id.clone())
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

impl IdentityEngine {
    pub fn new(
        directory: Arc<dyn Directory>,
        index: Arc<dyn VectorIndex>,
        config: IdentityConfig,
    ) -> Self {
        Self {
            directory,
            index,
            config,
            metrics: IdentityMetrics::detached(),
            collection_ready: AtomicBool::new(false),
            enrollments: Mutex::new(()),
        }
    }

    /// Records the latency and the outcome of every identification and enrollment.
    #[must_use]
    pub fn with_metrics(
        mut self,
        metrics: IdentityMetrics,
    ) -> Self {
        self.metrics = metrics;
        self
    }

    /// Creates the collection of the accepted model, so searches never meet a missing one.
    pub async fn prepare(&self) -> Result<(), StoreError> {
        self.index
            .ensure_collection(&self.config.collection(), self.config.dimension)
            .await?;
        self.collection_ready.store(true, Ordering::Release);

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(request_id = request_id(request.envelope.as_ref())))]
    pub async fn identify(
        &self,
        request: IdentifyRequest,
    ) -> IdentifyResponse {
        let started = Instant::now();
        let response = self.decide_identity(request, started).await;

        self.metrics.answered(
            Operation::Identify,
            response.outcome,
            response.decision,
            started.elapsed(),
        );

        response
    }

    async fn decide_identity(
        &self,
        request: IdentifyRequest,
        started: Instant,
    ) -> IdentifyResponse {
        let envelope = Envelope::new(&request_id(request.envelope.as_ref()), SERVICE);
        let answer = |outcome: Outcome, decision: Decision| IdentifyResponse {
            envelope: Some(envelope.clone()),
            outcome: outcome as i32,
            decision: decision as i32,
            ..IdentifyResponse::default()
        };

        let Some(tenant_id) = parse(&request.tenant_id) else {
            tracing::warn!(
                outcome = "rejected",
                reason = "invalid_tenant_id",
                elapsed_ms = elapsed_ms(started),
                "identification rejected"
            );

            return answer(Outcome::Rejected, Decision::Unspecified);
        };

        if let Some(refusal) = self.refusal(
            request.model.as_ref(),
            &request.embedding,
            request.liveness.as_ref(),
        ) {
            tracing::warn!(
                %tenant_id,
                outcome = "rejected",
                decision = IdentityMetrics::decision_label(refusal as i32),
                elapsed_ms = elapsed_ms(started),
                "identification rejected"
            );

            return answer(Outcome::Rejected, refusal);
        }

        let hits = match self
            .active_hits(tenant_id, &request.embedding, self.config.search_limit)
            .await
        {
            Ok(hits) => hits,
            Err(error) => {
                tracing::error!(
                    %tenant_id,
                    %error,
                    outcome = "unavailable",
                    elapsed_ms = elapsed_ms(started),
                    "search failed"
                );

                return answer(Outcome::Unavailable, Decision::Unspecified);
            }
        };

        let (decision, best) = self.decide(&hits);

        tracing::info!(
            %tenant_id,
            outcome = "ok",
            decision = IdentityMetrics::decision_label(decision as i32),
            best_score = best.map_or(0.0, |hit| hit.score),
            candidates = hits.len(),
            elapsed_ms = elapsed_ms(started),
            "identification decided"
        );

        let mut response = IdentifyResponse {
            best_score: best.map_or(0.0, |hit| hit.score),
            ..answer(Outcome::Ok, decision)
        };

        if let (Decision::Matched, Some(hit)) = (decision, best) {
            response.r#match = Some(Match {
                user_id: hit.user_id.to_string(),
                template_id: hit.template_id.to_string(),
                score: hit.score,
            });
            response.display_name = self.name_to_show(tenant_id, hit.user_id).await;
        }

        response
    }

    /// Why a vector may not be searched or stored: it comes from another model or holds a value
    /// that is not a number, or the worker did not confirm the face as live.
    fn refusal(
        &self,
        model: Option<&ModelRef>,
        embedding: &[f32],
        liveness: Option<&LivenessResult>,
    ) -> Option<Decision> {
        if !self.config.accepts(model, embedding.len()) || embedding.iter().any(|v| !v.is_finite())
        {
            return Some(Decision::ModelIncompatible);
        }

        if liveness.map(|result| result.verdict) != Some(LivenessVerdict::Live as i32) {
            return Some(Decision::LivenessFailed);
        }

        None
    }

    /// Whether `score` reaches `threshold`. Callers ask `!reaches(..)` to refuse, so a score
    /// or threshold that is not a number is a refusal: `NaN >= x` is false.
    fn reaches(
        score: f32,
        threshold: f32,
    ) -> bool {
        score >= threshold
    }

    /// Match, no match, or ambiguity, from hits ordered best first.
    fn decide<'a>(
        &self,
        hits: &'a [VectorHit],
    ) -> (Decision, Option<&'a VectorHit>) {
        let Some(best) = hits.first() else {
            return (Decision::NotFound, None);
        };

        // Written so that a score or threshold that is not a number is a refusal, not a match.
        if !Self::reaches(best.score, self.config.match_threshold) {
            return (Decision::NotFound, Some(best));
        }

        let runner_up = hits.iter().find(|hit| hit.user_id != best.user_id);

        match runner_up {
            Some(other)
                if other.score >= self.config.match_threshold
                    && best.score - other.score < self.config.ambiguity_margin =>
            {
                (Decision::Ambiguous, Some(best))
            }
            _ => (Decision::Matched, Some(best)),
        }
    }

    async fn name_to_show(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> String {
        match self.directory.tenant(tenant_id).await {
            Ok(Some(tenant)) if tenant.show_display_name => self
                .directory
                .display_name(tenant_id, user_id)
                .await
                .ok()
                .flatten()
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    #[tracing::instrument(skip_all, fields(request_id = request_id(request.envelope.as_ref())))]
    pub async fn enroll(
        &self,
        request: EnrollRequest,
    ) -> EnrollResponse {
        let started = Instant::now();
        let response = self.register(request, started).await;

        self.metrics.answered(
            Operation::Enroll,
            response.outcome,
            response.refusal,
            started.elapsed(),
        );

        response
    }

    async fn register(
        &self,
        request: EnrollRequest,
        started: Instant,
    ) -> EnrollResponse {
        let envelope = Envelope::new(&request_id(request.envelope.as_ref()), SERVICE);
        let answer = |outcome: Outcome, refusal: Decision| EnrollResponse {
            envelope: Some(envelope.clone()),
            outcome: outcome as i32,
            refusal: refusal as i32,
            ..EnrollResponse::default()
        };

        let Some(tenant_id) = parse(&request.tenant_id) else {
            tracing::warn!(
                outcome = "rejected",
                reason = "invalid_tenant_id",
                elapsed_ms = elapsed_ms(started),
                "enrollment rejected"
            );

            return answer(Outcome::Rejected, Decision::Unspecified);
        };

        if let Some(refusal) = self.refusal(
            request.model.as_ref(),
            &request.embedding,
            request.liveness.as_ref(),
        ) {
            tracing::warn!(
                %tenant_id,
                outcome = "rejected",
                decision = IdentityMetrics::decision_label(refusal as i32),
                elapsed_ms = elapsed_ms(started),
                "enrollment rejected"
            );

            return answer(Outcome::Rejected, refusal);
        }

        match self.enroll_checked(tenant_id, &request).await {
            Ok(Ok((user_id, template_id))) => {
                tracing::info!(
                    %tenant_id,
                    %user_id,
                    %template_id,
                    outcome = "enrolled",
                    elapsed_ms = elapsed_ms(started),
                    "template enrolled"
                );

                EnrollResponse {
                    user_id: user_id.to_string(),
                    template_id: template_id.to_string(),
                    ..answer(Outcome::Ok, Decision::Unspecified)
                }
            }
            Ok(Err(duplicate)) => {
                tracing::warn!(
                    %tenant_id,
                    outcome = "rejected",
                    decision = "ambiguous",
                    duplicate_score = duplicate.as_ref().map_or(0.0, |hit| hit.score),
                    elapsed_ms = elapsed_ms(started),
                    "enrollment rejected as duplicate"
                );

                EnrollResponse {
                    duplicate_of: duplicate,
                    ..answer(Outcome::Rejected, Decision::Ambiguous)
                }
            }
            Err(error) => {
                tracing::error!(
                    %tenant_id,
                    %error,
                    outcome = "unavailable",
                    elapsed_ms = elapsed_ms(started),
                    "enrollment failed"
                );

                answer(Outcome::Unavailable, Decision::Unspecified)
            }
        }
    }

    /// `Ok(Ok(ids))` on success, `Ok(Err(duplicate))` when the face is already someone else's.
    async fn enroll_checked(
        &self,
        tenant_id: Uuid,
        request: &EnrollRequest,
    ) -> Result<Result<(Uuid, Uuid), Option<Match>>, StoreError> {
        let collection = self.config.collection();
        let _serialised = self.enrollments.lock().await;

        if !self.collection_ready.load(Ordering::Acquire) {
            self.index
                .ensure_collection(&collection, self.config.dimension)
                .await?;
            self.collection_ready.store(true, Ordering::Release);
        }

        let existing = parse(&request.user_id);
        let hits = self
            .active_hits(tenant_id, &request.embedding, self.config.search_limit)
            .await?;

        if let Some(top) = hits.iter().find(|hit| {
            hit.score >= self.config.duplicate_threshold && Some(hit.user_id) != existing
        }) {
            return Ok(Err(Some(Match {
                user_id: top.user_id.to_string(),
                template_id: top.template_id.to_string(),
                score: top.score,
            })));
        }

        let name = (!request.display_name.is_empty()).then_some(request.display_name.as_str());
        let user_id = match existing {
            Some(user) if self.directory.user_exists(tenant_id, user).await? => user,
            Some(_) => return Err(StoreError::NotFound("user")),
            None => match parse(&request.terminal_id) {
                Some(terminal) => {
                    self.directory
                        .create_user_for_terminal(tenant_id, terminal, name)
                        .await?
                }
                None => self.directory.create_user(tenant_id, name).await?,
            },
        };
        let template_id = Uuid::new_v4();

        self.directory
            .create_template(&NewTemplate {
                id: template_id,
                user_id,
                tenant_id,
                model_id: self.config.model_id.clone(),
                model_version: self.config.model_version.clone(),
                dimension: self.config.dimension,
                collection: collection.clone(),
                quality_score: request.quality.as_ref().map(|q| q.face_confidence),
            })
            .await?;

        let point = IndexedPoint {
            template_id,
            user_id,
            tenant_id,
            vector: request.embedding.clone(),
        };

        if let Err(error) = self.index.upsert(&collection, &point).await {
            self.directory
                .revoke_template(tenant_id, template_id)
                .await?;

            return Err(error);
        }

        Ok(Ok((user_id, template_id)))
    }

    #[tracing::instrument(skip_all, fields(request_id = request_id(request.envelope.as_ref())))]
    pub async fn revoke(
        &self,
        request: RevokeRequest,
    ) -> RevokeResponse {
        let started = Instant::now();
        let envelope = Envelope::new(&request_id(request.envelope.as_ref()), SERVICE);
        let outcome = |outcome: Outcome, count: usize| RevokeResponse {
            envelope: Some(envelope.clone()),
            outcome: outcome as i32,
            revoked_templates: u32::try_from(count).unwrap_or(u32::MAX),
        };
        let (Some(tenant_id), Some(target)) = (parse(&request.tenant_id), request.target) else {
            tracing::warn!(
                outcome = "rejected",
                reason = "invalid_revoke_request",
                elapsed_ms = elapsed_ms(started),
                "revocation rejected"
            );

            return outcome(Outcome::Rejected, 0);
        };

        let revoked = match target {
            Target::TemplateId(id) => {
                let Some(id) = parse(&id) else {
                    tracing::warn!(
                        %tenant_id,
                        outcome = "rejected",
                        reason = "invalid_template_id",
                        elapsed_ms = elapsed_ms(started),
                        "revocation rejected"
                    );

                    return outcome(Outcome::Rejected, 0);
                };

                self.directory
                    .revoke_template(tenant_id, id)
                    .await
                    .map(|found| found.into_iter().collect())
            }
            Target::UserId(id) => {
                let Some(id) = parse(&id) else {
                    tracing::warn!(
                        %tenant_id,
                        outcome = "rejected",
                        reason = "invalid_user_id",
                        elapsed_ms = elapsed_ms(started),
                        "revocation rejected"
                    );

                    return outcome(Outcome::Rejected, 0);
                };

                self.directory.revoke_user_templates(tenant_id, id).await
            }
        };

        match self.remove_vectors(tenant_id, revoked).await {
            Ok(count) => {
                tracing::info!(
                    %tenant_id,
                    revoked_templates = count,
                    outcome = "ok",
                    elapsed_ms = elapsed_ms(started),
                    "templates revoked"
                );

                outcome(Outcome::Ok, count)
            }
            Err(error) => {
                tracing::error!(
                    %tenant_id,
                    %error,
                    outcome = "unavailable",
                    elapsed_ms = elapsed_ms(started),
                    "revocation failed"
                );

                outcome(Outcome::Unavailable, 0)
            }
        }
    }

    #[tracing::instrument(skip_all, fields(request_id = request_id(request.envelope.as_ref())))]
    pub async fn erase(
        &self,
        request: EraseRequest,
    ) -> EraseResponse {
        let started = Instant::now();
        let envelope = Envelope::new(&request_id(request.envelope.as_ref()), SERVICE);
        let outcome = |outcome: Outcome, count: usize| EraseResponse {
            envelope: Some(envelope.clone()),
            outcome: outcome as i32,
            erased_templates: u32::try_from(count).unwrap_or(u32::MAX),
        };
        let (Some(tenant_id), Some(user_id)) = (parse(&request.tenant_id), parse(&request.user_id))
        else {
            tracing::warn!(
                outcome = "rejected",
                reason = "invalid_erase_request",
                elapsed_ms = elapsed_ms(started),
                "erasure rejected"
            );

            return outcome(Outcome::Rejected, 0);
        };

        match self
            .remove_vectors(
                tenant_id,
                self.directory.erase_user(tenant_id, user_id).await,
            )
            .await
        {
            Ok(count) => {
                tracing::info!(
                    %tenant_id,
                    %user_id,
                    erased_templates = count,
                    outcome = "ok",
                    elapsed_ms = elapsed_ms(started),
                    "user erased"
                );

                outcome(Outcome::Ok, count)
            }
            Err(error) => {
                tracing::error!(
                    %tenant_id,
                    %user_id,
                    %error,
                    outcome = "unavailable",
                    elapsed_ms = elapsed_ms(started),
                    "erasure failed"
                );

                outcome(Outcome::Unavailable, 0)
            }
        }
    }

    /// Deletes the vectors of revoked templates whose removal is not yet confirmed, then
    /// confirms it; returns how many there were. Deleting a vector twice is harmless, so a
    /// retry after a partial failure completes the job.
    async fn remove_vectors(
        &self,
        tenant_id: Uuid,
        revoked: Result<Vec<TemplateRecord>, StoreError>,
    ) -> Result<usize, StoreError> {
        let revoked = revoked?;
        let mut by_collection: BTreeMap<&str, Vec<Uuid>> = BTreeMap::new();

        for template in &revoked {
            by_collection
                .entry(template.collection.as_str())
                .or_default()
                .push(template.id);
        }

        for (collection, ids) in &by_collection {
            self.index.remove(collection, ids).await?;
        }

        let ids: Vec<Uuid> = revoked.iter().map(|template| template.id).collect();

        if !ids.is_empty() {
            self.directory.mark_vectors_removed(tenant_id, &ids).await?;
        }

        Ok(revoked.len())
    }

    /// The nearest vectors whose template is still active in the directory. A vector left
    /// behind by a removal that has not finished yet is never a candidate.
    async fn active_hits(
        &self,
        tenant_id: Uuid,
        embedding: &[f32],
        limit: u64,
    ) -> Result<Vec<VectorHit>, StoreError> {
        let hits = self
            .index
            .search(&self.config.collection(), tenant_id, embedding, limit)
            .await?;

        if hits.is_empty() {
            return Ok(hits);
        }

        let ids: Vec<Uuid> = hits.iter().map(|hit| hit.template_id).collect();
        let active = self.directory.active_templates(tenant_id, &ids).await?;

        Ok(hits
            .into_iter()
            .filter(|hit| active.contains(&hit.template_id))
            .collect())
    }
}
