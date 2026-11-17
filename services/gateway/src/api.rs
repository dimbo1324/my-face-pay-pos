//! JSON shapes of the terminal API (`contracts/openapi/terminal-v1.yaml`).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use facepay_proto::facepay::common::v1::Decision;
use facepay_proto::facepay::common::v1::EncodedImage;
use facepay_proto::facepay::common::v1::FaceCrop;
use facepay_proto::facepay::common::v1::LivenessResult;
use facepay_proto::facepay::common::v1::LivenessVerdict;
use facepay_proto::facepay::common::v1::QualityReport;
use facepay_proto::facepay::common::v1::encoded_image::Encoding;
use facepay_proto::facepay::common::v1::face_crop::PixelFormat;
use serde::Deserialize;
use serde::Serialize;

pub(crate) const CROP_SIDE: u32 = 112;
pub(crate) const CROP_BYTES: usize = 112 * 112 * 3;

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
            "rgb24" => Encoding::Rgb24,
            "jpeg" => Encoding::Jpeg,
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
        if self.version.is_empty()
            || self.version.len() > MAX_CONSENT_VERSION
            || !self.version.bytes().all(is_token_byte)
        {
            return None;
        }

        let granted_at_unix = time::OffsetDateTime::parse(
            &self.granted_at,
            &time::format_description::well_known::Rfc3339,
        )
        .ok()?
        .unix_timestamp();

        (granted_at_unix <= now_unix.saturating_add(CONSENT_SKEW_SECONDS)).then(|| ValidConsent {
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
        Decision::Matched => "matched",
        Decision::NotFound | Decision::Unspecified => "not_found",
        Decision::Ambiguous => "ambiguous",
        Decision::LivenessFailed => "liveness_failed",
        Decision::QualityRejected => "quality_rejected",
        Decision::ModelIncompatible => "model_incompatible",
    }
}

impl CropJson {
    /// Decodes and validates the crop; `None` when it is not exactly 112×112 RGB.
    pub(crate) fn decode(&self) -> Option<FaceCrop> {
        if self.format != "rgb24" || self.width != CROP_SIDE || self.height != CROP_SIDE {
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
            "live" => LivenessVerdict::Live,
            "spoof" => LivenessVerdict::Spoof,
            "uncertain" => LivenessVerdict::Uncertain,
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
