use crate::LivenessChecker;
use crate::LivenessInput;
use crate::ModelError;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;

const UNDECIDED_MODEL_ID: &str = "none";
const UNDECIDED_MODEL_VERSION: &str = "0";

/// Stands in until a presentation-attack model with a cleared weights licence exists (see
/// `models-storage/README.md`). It never says `LIVE`, so the chain refuses every attempt
/// that depends on the server's liveness verdict: fail closed.
#[derive(Debug, Default)]
pub struct UndecidedLiveness;

impl UndecidedLiveness {
    pub fn new() -> Self {
        Self
    }
}

impl LivenessChecker for UndecidedLiveness {
    fn check(
        &self,
        _input: &LivenessInput<'_>,
    ) -> Result<LivenessResult, ModelError> {
        Ok(LivenessResult {
            verdict: LivenessVerdict::Uncertain as i32,
            score: 0.0,
            model_id: UNDECIDED_MODEL_ID.to_owned(),
            model_version: UNDECIDED_MODEL_VERSION.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::crop;

    #[test]
    fn it_never_confirms_liveness() {
        let result = UndecidedLiveness::new()
            .check(&LivenessInput {
                aligned: &crop(1),
                context: None,
            })
            .expect("no failure");

        assert_eq!(result.verdict, LivenessVerdict::Uncertain as i32);
    }
}
