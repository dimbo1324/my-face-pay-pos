use facepay_proto::facepay::common::v1::ModelRef;
use facepay_store::collection_name;
use serde::Deserialize;
use std::ops::RangeInclusive;

const MIN_SIMILARITY_THRESHOLD: f32 = 0.0;

const MAX_SIMILARITY_THRESHOLD: f32 = 1.0;

const MAX_AMBIGUITY_MARGIN: f32 = 0.5;

pub(crate) const DUPLICATE_ABOVE_MATCH: &str = "duplicate_threshold_above_match_threshold";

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
    /// Similarity at which a new enrollment counts as a duplicate of an existing person. It
    /// must not exceed `match_threshold`: otherwise a face that payment recognises can still
    /// enroll as a new person.
    pub duplicate_threshold: f32,
    pub search_limit: u64,
}

/// A decision setting that would make the service say yes to the wrong person, or never say
/// anything but no.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("identity setting {0} is out of range or contradicts another setting")]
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

        if self.duplicate_threshold > self.match_threshold {
            return Err(ConfigError(DUPLICATE_ABOVE_MATCH));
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

    pub(crate) fn accepts(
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

    pub(crate) fn collection(&self) -> String {
        collection_name(&self.model_id, &self.model_version)
    }

    /// The collection of templates protected under `key_version`. Protected vectors live
    /// apart from raw ones and from every other key version: a search compares only vectors
    /// of one transform.
    pub(crate) fn protected_collection(
        &self,
        key_version: &str,
    ) -> String {
        collection_name(
            &self.model_id,
            &format!("{}__protected__{key_version}", self.model_version),
        )
    }
}
