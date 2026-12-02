//! JSON shapes of the terminal API (`contracts/openapi/terminal-v1.yaml`).

use crate::shared::DECISION_AMBIGUOUS;
use crate::shared::DECISION_LIVENESS_FAILED;
use crate::shared::DECISION_MATCHED;
use crate::shared::DECISION_MODEL_INCOMPATIBLE;
use crate::shared::DECISION_NOT_FOUND;
use crate::shared::DECISION_QUALITY_REJECTED;
use crate::shared::ENCODING_JPEG;
use crate::shared::ENCODING_RGB24;
use crate::shared::VERDICT_LIVE;
use crate::shared::VERDICT_SPOOF;
use crate::shared::VERDICT_UNCERTAIN;
use crate::shared::validate_consent;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::EncodedImage;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::Outcome;
use facepay_proto::facepay::common::v1::QualityReport;
use facepay_proto::facepay::common::v1::encoded_image::Encoding;
use facepay_proto::facepay::common::v1::face_crop::PixelFormat;
use facepay_proto::facepay::identity::v1::EnrollResponse;
use serde::Deserialize;
use serde::Serialize;
use uuid::Uuid;

pub(crate) const CROP_SIDE: u32 = 112;
pub(crate) const CROP_BYTES: usize = 112 * 112 * 3;
pub(crate) const MAX_REFERENCE_CHARS: usize = 64;

/// Longest display name, in characters: the contract's `maxLength` and the `users` column check.
pub(crate) const MAX_DISPLAY_NAME_CHARS: usize = 80;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CropJson {
    pub(crate) format: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) data: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct QualityJson {
    pub(crate) face_confidence: f32,
    pub(crate) sharpness: f32,
    #[serde(default)]
    pub(crate) yaw: f32,
    #[serde(default)]
    pub(crate) pitch: f32,
    #[serde(default)]
    pub(crate) roll: f32,
    #[serde(default)]
    pub(crate) face_width_ratio: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LivenessJson {
    pub(crate) verdict: String,
    pub(crate) score: f32,
    pub(crate) model_id: String,
    pub(crate) model_version: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct IdentificationRequestJson {
    pub(crate) crop: CropJson,
    pub(crate) quality: QualityJson,
    pub(crate) liveness: LivenessJson,
    /// A wider view around the face for the server's liveness check. Optional, so a terminal
    /// that does not send it still works against this gateway.
    #[serde(default)]
    pub(crate) context: Option<ContextJson>,
}

/// Longest side of a context image, in pixels.
pub(crate) const CONTEXT_MAX_SIDE: u32 = 512;

/// Largest context image once decoded: a 224x224 RGB view is 147 456 bytes; a JPEG of it is far
/// smaller. With the crop it stays inside the identification body limit.
pub(crate) const CONTEXT_MAX_BYTES: usize = 192 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ContextJson {
    pub(crate) encoding: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) data: String,
}

impl ContextJson {
    /// Decodes and bounds the picture; `None` when it is of an unknown encoding, too big or
    /// does not match its stated size. The content is not interpreted here.
    pub(crate) fn decode(&self) -> Option<EncodedImage> {
        let encoding = match self.encoding.as_str() {
            ENCODING_RGB24 => Encoding::Rgb24,
            ENCODING_JPEG => Encoding::Jpeg,
            _ => return None,
        };

        if !(1..=CONTEXT_MAX_SIDE).contains(&self.width)
            || !(1..=CONTEXT_MAX_SIDE).contains(&self.height)
        {
            return None;
        }

        let data = STANDARD
            .decode(&self.data)
            .ok()
            .filter(|data| !data.is_empty() && data.len() <= CONTEXT_MAX_BYTES)?;

        if encoding == Encoding::Rgb24
            && data.len() != self.width as usize * self.height as usize * 3
        {
            return None;
        }

        Some(EncodedImage {
            encoding: encoding as i32,
            width: self.width,
            height: self.height,
            data,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct EnrollmentRequestJson {
    #[serde(default)]
    pub(crate) user_id: Option<String>,
    #[serde(default)]
    pub(crate) display_name: Option<String>,
    pub(crate) crop: CropJson,
    pub(crate) quality: QualityJson,
    pub(crate) liveness: LivenessJson,
    /// The same wider view as on identification, for the server's liveness check.
    #[serde(default)]
    pub(crate) context: Option<ContextJson>,
    /// The customer's consent as the operator confirmed it. Optional unless the gateway
    /// requires it (`require_enrollment_consent`).
    #[serde(default)]
    pub(crate) consent: Option<ConsentJson>,
}

impl EnrollmentRequestJson {
    /// The display name to store, empty when none was given; `None` when it is longer than the
    /// contract allows or carries a control character. It is shown later on terminals and in
    /// operator tools, so an escape sequence must never reach the store.
    pub(crate) fn checked_display_name(&self) -> Option<String> {
        let name = self.display_name.as_deref().unwrap_or_default();

        (name.chars().count() <= MAX_DISPLAY_NAME_CHARS && !name.chars().any(char::is_control))
            .then(|| name.to_owned())
    }
}

/// Longest consent version, the same bound as on the bank channel.
pub(crate) const MAX_CONSENT_VERSION: usize = 64;

/// How far ahead of the gateway clock a consent moment may lie (clock skew).
pub(crate) const CONSENT_SKEW_SECONDS: i64 = 300;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ConsentJson {
    /// Which consent text the customer accepted, for example `es-UY-2026-11`.
    pub(crate) version: String,
    /// When it was accepted, RFC 3339.
    pub(crate) granted_at: String,
}

/// A consent that passed its checks: what the audit event records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidConsent {
    pub(crate) version: String,
    pub(crate) granted_at_unix: i64,
}

impl ConsentJson {
    /// The consent, or `None` when the version is not a short token or the moment is not
    /// RFC 3339 or lies in the future beyond the allowed skew.
    pub(crate) fn validate(
        &self,
        now_unix: i64,
    ) -> Option<ValidConsent> {
        let granted_at_unix = validate_consent(&self.version, &self.granted_at, now_unix)?;

        Some(ValidConsent {
            version: self.version.clone(),
            granted_at_unix,
        })
    }
}

impl ValidConsent {
    /// The audit reason of an enrollment made under this consent. The version is a token, so
    /// it cannot break the `key=value` layout.
    pub(crate) fn audit_reason(&self) -> String {
        format!(
            "CONSENT version={} granted_at={}",
            self.version, self.granted_at_unix
        )
    }
}

/// The characters of a version or reference token: letters, digits and `._:-`.
pub(crate) fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-')
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersonJson {
    pub(crate) user_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) display_name: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IdentificationResponseJson {
    pub(crate) request_id: String,
    pub(crate) decision: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) person: Option<PersonJson>,
    /// For `matched` only: until when a payment may use this identification (RFC 3339, UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) decision_expires_at: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnrollmentResponseJson {
    pub(crate) request_id: String,
    pub(crate) accepted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) refusal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) template_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) duplicate_of_user_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HealthJson {
    pub(crate) status: &'static str,
    pub(crate) version: &'static str,
    pub(crate) server_time: String,
}

/// The wire name of a decision.
pub(crate) const fn decision_name(decision: Decision) -> &'static str {
    match decision {
        Decision::Matched => DECISION_MATCHED,
        Decision::NotFound | Decision::Unspecified => DECISION_NOT_FOUND,
        Decision::Ambiguous => DECISION_AMBIGUOUS,
        Decision::LivenessFailed => DECISION_LIVENESS_FAILED,
        Decision::QualityRejected => DECISION_QUALITY_REJECTED,
        Decision::ModelIncompatible => DECISION_MODEL_INCOMPATIBLE,
    }
}

impl CropJson {
    /// Decodes and validates the crop; `None` when it is not exactly 112×112 RGB.
    pub(crate) fn decode(&self) -> Option<FaceCrop> {
        if self.format != ENCODING_RGB24 || self.width != CROP_SIDE || self.height != CROP_SIDE {
            return None;
        }

        let data = STANDARD
            .decode(&self.data)
            .ok()
            .filter(|data| data.len() == CROP_BYTES)?;

        Some(FaceCrop {
            format: PixelFormat::Rgb24 as i32,
            width: self.width,
            height: self.height,
            data,
        })
    }
}

impl QualityJson {
    /// `None` when a value is outside its range.
    pub(crate) fn to_proto(&self) -> Option<QualityReport> {
        let in_unit = |value: f32| (0.0..=1.0).contains(&value);

        (in_unit(self.face_confidence)
            && self.sharpness >= 0.0
            && self.sharpness.is_finite()
            && (self.face_width_ratio == 0.0 || in_unit(self.face_width_ratio)))
        .then_some(QualityReport {
            face_confidence: self.face_confidence,
            sharpness: self.sharpness,
            yaw: self.yaw,
            pitch: self.pitch,
            roll: self.roll,
            face_width_ratio: self.face_width_ratio,
        })
    }
}

impl LivenessJson {
    pub(crate) fn to_proto(&self) -> Option<LivenessResult> {
        let verdict = match self.verdict.as_str() {
            VERDICT_LIVE => LivenessVerdict::Live,
            VERDICT_SPOOF => LivenessVerdict::Spoof,
            VERDICT_UNCERTAIN => LivenessVerdict::Uncertain,
            _ => return None,
        };

        (0.0..=1.0).contains(&self.score).then(|| LivenessResult {
            verdict: verdict as i32,
            score: self.score,
            model_id: self.model_id.clone(),
            model_version: self.model_version.clone(),
        })
    }
}

/// What a terminal sent about one face, checked and converted: the crop, the terminal's own
/// reports, and the optional wider view for the server's liveness check.
pub(crate) struct FaceEvidence {
    pub(crate) crop: FaceCrop,
    pub(crate) quality: QualityReport,
    pub(crate) liveness: LivenessResult,
    pub(crate) context: Option<EncodedImage>,
}

impl FaceEvidence {
    /// Converts and checks what the request carries; `None` when any part is invalid. A context
    /// that is absent is fine, one that is present and invalid is not.
    pub(crate) fn parse(
        crop: &CropJson,
        quality: &QualityJson,
        liveness: &LivenessJson,
        context: Option<&ContextJson>,
    ) -> Option<Self> {
        Some(Self {
            crop: crop.decode()?,
            quality: quality.to_proto()?,
            liveness: liveness.to_proto()?,
            context: match context {
                Some(context) => Some(context.decode()?),
                None => None,
            },
        })
    }
}

impl EnrollmentResponseJson {
    pub(crate) fn from_proto(
        request_id: &str,
        enrolled: &EnrollResponse,
    ) -> Self {
        let accepted = enrolled.outcome == Outcome::Ok as i32;
        let non_empty = |value: &str| (!value.is_empty()).then(|| value.to_owned());

        Self {
            request_id: request_id.to_owned(),
            accepted,
            refusal: (!accepted).then(|| {
                decision_name(Decision::try_from(enrolled.refusal).unwrap_or(Decision::Unspecified))
                    .to_owned()
            }),
            user_id: non_empty(&enrolled.user_id),
            template_id: non_empty(&enrolled.template_id),
            duplicate_of_user_id: enrolled
                .duplicate_of
                .as_ref()
                .map(|found| found.user_id.clone()),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PaymentRequestJson {
    pub(crate) identification_request_id: String,
    pub(crate) amount: MoneyJson,
    #[serde(default)]
    pub(crate) reference: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MoneyJson {
    pub(crate) minor: i64,
    pub(crate) currency: String,
}

/// A payment request that passed every check.
pub(crate) struct Order {
    pub(crate) identification_request_id: Uuid,
    pub(crate) amount_minor: i64,
    pub(crate) currency: &'static str,
    pub(crate) reference: String,
}

impl PaymentRequestJson {
    pub(crate) fn validate(&self) -> Option<Order> {
        let reference = self.reference.as_deref().unwrap_or_default();
        let currency = facepay_store::Currency::parse(&self.amount.currency)?.code();

        if self.amount.minor <= 0
            || reference.chars().count() > MAX_REFERENCE_CHARS
            || reference.chars().any(char::is_control)
        {
            return None;
        }

        Some(Order {
            identification_request_id: Uuid::parse_str(&self.identification_request_id).ok()?,
            amount_minor: self.amount.minor,
            currency,
            reference: reference.to_owned(),
        })
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PaymentResponseJson {
    pub(crate) request_id: String,
    pub(crate) status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) payment_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<&'static str>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VoidResponseJson {
    pub(crate) payment_id: String,
    pub(crate) status: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crop(data: &str) -> CropJson {
        CropJson {
            format: "rgb24".to_owned(),
            width: 112,
            height: 112,
            data: data.to_owned(),
        }
    }

    #[test]
    fn only_an_exact_112_rgb_crop_decodes() {
        let valid = STANDARD.encode(vec![0_u8; CROP_BYTES]);

        assert!(crop(&valid).decode().is_some());
        assert!(crop(&STANDARD.encode(vec![0_u8; 10])).decode().is_none());
        assert!(crop("not base64 !!").decode().is_none());

        let mut wrong_size = crop(&valid);

        wrong_size.width = 64;

        assert!(wrong_size.decode().is_none());

        let mut wrong_format = crop(&valid);

        wrong_format.format = "bgr24".to_owned();

        assert!(wrong_format.decode().is_none());
    }

    #[test]
    fn quality_and_liveness_values_are_range_checked() {
        let quality = |confidence: f32, sharpness: f32| QualityJson {
            face_confidence: confidence,
            sharpness,
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            face_width_ratio: 0.5,
        };

        assert!(quality(0.9, 10.0).to_proto().is_some());
        assert!(quality(1.5, 10.0).to_proto().is_none());
        assert!(quality(0.9, -1.0).to_proto().is_none());
        assert!(quality(0.9, f32::INFINITY).to_proto().is_none());

        let liveness = |verdict: &str, score: f32| LivenessJson {
            verdict: verdict.to_owned(),
            score,
            model_id: "m".to_owned(),
            model_version: "1".to_owned(),
        };

        assert!(liveness("live", 0.9).to_proto().is_some());
        assert!(liveness("spoof", 0.1).to_proto().is_some());
        assert!(liveness("maybe", 0.5).to_proto().is_none());
        assert!(liveness("live", 2.0).to_proto().is_none());
    }

    #[test]
    fn a_display_name_is_bounded_by_characters_and_refuses_control_characters() {
        let enrollment = |name: Option<String>| EnrollmentRequestJson {
            user_id: None,
            display_name: name,
            crop: crop(""),
            quality: QualityJson {
                face_confidence: 1.0,
                sharpness: 1.0,
                yaw: 0.0,
                pitch: 0.0,
                roll: 0.0,
                face_width_ratio: 0.0,
            },
            liveness: LivenessJson {
                verdict: "live".to_owned(),
                score: 1.0,
                model_id: "m".to_owned(),
                model_version: "1".to_owned(),
            },
            context: None,
            consent: None,
        };
        let longest = "ñ".repeat(MAX_DISPLAY_NAME_CHARS);

        assert_eq!(enrollment(None).checked_display_name(), Some(String::new()));
        assert_eq!(
            enrollment(Some("Martina".to_owned())).checked_display_name(),
            Some("Martina".to_owned())
        );
        assert_eq!(
            enrollment(Some(longest.clone())).checked_display_name(),
            Some(longest)
        );

        for refused in [
            "a".repeat(MAX_DISPLAY_NAME_CHARS + 1),
            "Mar\u{1b}[2Jtina".to_owned(),
            "Martina\nAdmin".to_owned(),
            "Martina\u{0}".to_owned(),
            "Martina\u{9b}".to_owned(),
        ] {
            assert_eq!(
                enrollment(Some(refused.clone())).checked_display_name(),
                None,
                "{refused:?}"
            );
        }
    }

    #[test]
    fn unknown_fields_are_rejected_and_every_decision_has_a_wire_name() {
        let json = r#"{"crop":{"format":"rgb24","width":112,"height":112,"data":"","extra":1},
            "quality":{"faceConfidence":1,"sharpness":1},
            "liveness":{"verdict":"live","score":1,"modelId":"m","modelVersion":"1"}}"#;

        assert!(serde_json::from_str::<IdentificationRequestJson>(json).is_err());
        assert_eq!(decision_name(Decision::Matched), "matched");
        assert_eq!(
            decision_name(Decision::ModelIncompatible),
            "model_incompatible"
        );
    }
}
