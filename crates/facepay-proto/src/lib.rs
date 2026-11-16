//! Protobuf contracts shared by the backend services. The `.proto` files in `proto/` are
//! the source of truth; this crate compiles them and names the NATS subjects and
//! JetStream streams that carry them.

#![allow(clippy::pedantic, unreachable_pub, missing_debug_implementations)]

mod subjects;

pub use prost_types::Timestamp;
pub use subjects::JetStreamStream;
pub use subjects::Subject;

impl facepay::common::v1::Envelope {
    /// An envelope stamped with the current time, for a message produced by `producer`.
    pub fn new(
        request_id: &str,
        producer: &str,
    ) -> Self {
        Self {
            request_id: request_id.to_owned(),
            producer: producer.to_owned(),
            produced_at: Some(std::time::SystemTime::now().into()),
            schema_version: 1,
        }
    }
}

pub mod facepay {
    pub mod common {
        pub mod v1 {
            include!(concat!(env!("OUT_DIR"), "/facepay.common.v1.rs"));
        }
    }

    pub mod biometrics {
        pub mod v1 {
            include!(concat!(env!("OUT_DIR"), "/facepay.biometrics.v1.rs"));
        }
    }

    pub mod identity {
        pub mod v1 {
            include!(concat!(env!("OUT_DIR"), "/facepay.identity.v1.rs"));
        }
    }

    pub mod payments {
        pub mod v1 {
            include!(concat!(env!("OUT_DIR"), "/facepay.payments.v1.rs"));
        }
    }

    pub mod audit {
        pub mod v1 {
            include!(concat!(env!("OUT_DIR"), "/facepay.audit.v1.rs"));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::facepay::audit::v1::AuditEvent;
    use crate::facepay::audit::v1::EventKind;
    use crate::facepay::biometrics::v1::ExtractRequest;
    use crate::facepay::common::v1::Decision;
    use crate::facepay::common::v1::Envelope;
    use crate::facepay::common::v1::FaceCrop;
    use crate::facepay::common::v1::ModelRef;
    use crate::facepay::common::v1::face_crop::PixelFormat;
    use crate::facepay::identity::v1::IdentifyResponse;
    use crate::facepay::identity::v1::RevokeRequest;
    use crate::facepay::identity::v1::revoke_request::Target;
    use prost::Message;

    fn envelope() -> Envelope {
        Envelope {
            request_id: "0b2f6d1e-6a53-4d0e-9d5f-3c1d0a6f4b11".to_owned(),
            producer: "gateway".to_owned(),
            produced_at: None,
            schema_version: 1,
        }
    }

    #[test]
    fn a_crop_request_survives_the_wire() {
        let request = ExtractRequest {
            envelope: Some(envelope()),
            crop: Some(FaceCrop {
                format: PixelFormat::Rgb24 as i32,
                width: 112,
                height: 112,
                data: vec![7; 112 * 112 * 3],
            }),
            terminal_quality: None,
            terminal_liveness: None,
            ..ExtractRequest::default()
        };

        let decoded = ExtractRequest::decode(request.encode_to_vec().as_slice()).unwrap();

        assert_eq!(decoded, request);
    }

    #[test]
    fn a_request_with_a_context_and_frames_survives_and_one_without_them_still_reads() {
        use crate::facepay::common::v1::EncodedImage;
        use crate::facepay::common::v1::encoded_image::Encoding;

        let wide = ExtractRequest {
            envelope: Some(envelope()),
            context: Some(EncodedImage {
                encoding: Encoding::Jpeg as i32,
                width: 224,
                height: 224,
                data: vec![9; 1_000],
            }),
            frames: vec![FaceCrop {
                format: PixelFormat::Rgb24 as i32,
                width: 112,
                height: 112,
                data: vec![1; 112 * 112 * 3],
            }],
            ..ExtractRequest::default()
        };

        assert_eq!(
            ExtractRequest::decode(wide.encode_to_vec().as_slice()).unwrap(),
            wide
        );

        // What an older gateway sends carries neither field; a newer worker reads it as none.
        let old = ExtractRequest {
            envelope: Some(envelope()),
            ..ExtractRequest::default()
        };
        let read = ExtractRequest::decode(old.encode_to_vec().as_slice()).unwrap();

        assert!(read.context.is_none() && read.frames.is_empty());
    }

    #[test]
    fn an_unset_decision_is_not_a_match() {
        let response = IdentifyResponse::default();

        assert_eq!(response.decision, Decision::Unspecified as i32);
        assert_ne!(response.decision, Decision::Matched as i32);
        assert!(response.r#match.is_none());
    }

    #[test]
    fn revocation_targets_exactly_one_thing() {
        let request = RevokeRequest {
            envelope: Some(envelope()),
            tenant_id: "t".to_owned(),
            target: Some(Target::UserId("u".to_owned())),
        };
        let decoded = RevokeRequest::decode(request.encode_to_vec().as_slice()).unwrap();

        assert!(matches!(decoded.target, Some(Target::UserId(ref id)) if id == "u"));
    }

    #[test]
    fn the_audit_event_has_no_field_for_biometric_data() {
        let event = AuditEvent {
            envelope: Some(envelope()),
            kind: EventKind::Identification as i32,
            model: Some(ModelRef {
                model_id: "sface".to_owned(),
                model_version: "2021dec".to_owned(),
                dimension: 128,
            }),
            ..AuditEvent::default()
        };
        let text = format!("{event:?}").to_lowercase();

        assert!(!text.contains("embedding"));
        assert!(!text.contains("crop"));
    }
}
