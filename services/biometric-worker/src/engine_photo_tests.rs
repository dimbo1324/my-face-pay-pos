use super::*;

#[tokio::test]
async fn crop_format_dimension_and_byte_length_mismatches_are_refused() {
    TestLogging::install(env!("CARGO_CRATE_NAME"));

    let checker = Arc::new(SeesContext::default());
    let engine = WorkerEngine::new(
        Arc::new(DeterministicEmbedder::new()),
        Arc::clone(&checker) as Arc<dyn LivenessChecker>,
        QualityLimits {
            min_face_confidence: 0.5,
            min_sharpness: 20.0,
        },
    );
    let mut unspecified_fmt = crop(1);

    unspecified_fmt.format = PixelFormat::Unspecified as i32;

    let mut unknown_fmt = crop(1);

    unknown_fmt.format = 99;

    let mut wrong_height = crop(1);

    wrong_height.height = 111;

    let mut wrong_width = crop(1);

    wrong_width.width = 111;

    let mut short_bytes = crop(1);

    short_bytes.data.pop();

    let mut long_bytes = crop(1);

    long_bytes.data.push(0);

    for bad in [
        unspecified_fmt,
        unknown_fmt,
        wrong_height,
        wrong_width,
        short_bytes,
        long_bytes,
    ] {
        let response = engine.extract(request(Some(bad), 0.9)).await;

        assert_eq!(response.outcome, Outcome::Rejected as i32);
        assert_eq!(response.refusal, Decision::QualityRejected as i32);
        assert_eq!(response.embedding, Vec::<f32>::new());
    }

    assert_eq!(*checker.0.lock().unwrap(), Vec::new());
}

#[tokio::test]
async fn quality_exact_boundaries_pass_and_below_or_non_finite_values_are_refused() {
    let engine = engine(LivenessVerdict::Live);
    let exact = ExtractRequest {
        envelope: Some(Envelope::new("r1", "gateway")),
        crop: Some(crop(1)),
        terminal_quality: Some(QualityReport {
            face_confidence: 0.5,
            sharpness: 20.0,
            ..QualityReport::default()
        }),
        ..ExtractRequest::default()
    };

    assert_eq!(engine.extract(exact).await.outcome, Outcome::Ok as i32);

    for (confidence, sharpness) in [
        (0.4999, 20.0),
        (0.5, 19.999),
        (f32::NEG_INFINITY, 100.0),
        (0.9, f32::NAN),
        (0.9, f32::NEG_INFINITY),
    ] {
        let req = ExtractRequest {
            envelope: Some(Envelope::new("r1", "gateway")),
            crop: Some(crop(1)),
            terminal_quality: Some(QualityReport {
                face_confidence: confidence,
                sharpness,
                ..QualityReport::default()
            }),
            ..ExtractRequest::default()
        };
        let res = engine.extract(req).await;

        assert_eq!(res.outcome, Outcome::Rejected as i32);
        assert_eq!(res.refusal, Decision::QualityRejected as i32);
    }
}

#[derive(Debug)]
enum PhotoBehaviour {
    Ok(u32),
    Refused(PhotoRefusal, u32),
    Failed,
    Panic,
}

impl FaceNormalizer for PhotoBehaviour {
    fn normalize(
        &self,
        _photo: &[u8],
        _format: PhotoFormat,
        _selection: FaceSelection,
    ) -> Result<NormalizedFace, NormalizeError> {
        match self {
            Self::Ok(faces_found) => Ok(NormalizedFace {
                crop: crop(1),
                quality: QualityReport {
                    face_confidence: 0.9,
                    sharpness: 100.0,
                    ..QualityReport::default()
                },
                faces_found: *faces_found,
            }),
            Self::Refused(reason, faces_found) => Err(NormalizeError::Refused {
                reason: *reason,
                faces_found: *faces_found,
            }),
            Self::Failed => Err(NormalizeError::Failed(ModelError::Inference(
                "detector crashed".to_owned(),
            ))),
            Self::Panic => panic!("normalizer panicked"),
        }
    }
}

#[tokio::test]
async fn extract_photo_without_normalizer_is_unavailable() {
    let response = engine(LivenessVerdict::Live)
        .extract_photo(photo_request())
        .await;

    assert_eq!(response.outcome, Outcome::Unavailable as i32);
    assert!(response.extraction.is_none());
}

#[tokio::test]
async fn extract_photo_maps_refusals_errors_panics_and_downstream_liveness() {
    let refused = engine(LivenessVerdict::Live)
        .with_normalizer(
            Arc::new(PhotoBehaviour::Refused(PhotoRefusal::SeveralFaces, 3)),
            1,
        )
        .extract_photo(photo_request())
        .await;

    assert_eq!(refused.outcome, Outcome::Rejected as i32);
    assert_eq!(refused.photo_refusal, PhotoRefusal::SeveralFaces as i32);
    assert_eq!(refused.faces_found, 3);
    assert!(refused.extraction.is_none());

    for broken in [PhotoBehaviour::Failed, PhotoBehaviour::Panic] {
        let res = engine(LivenessVerdict::Live)
            .with_normalizer(Arc::new(broken), 1)
            .extract_photo(photo_request())
            .await;

        assert_eq!(res.outcome, Outcome::InternalError as i32);
        assert!(res.extraction.is_none());
    }

    let spoofed = engine(LivenessVerdict::Spoof)
        .with_normalizer(Arc::new(PhotoBehaviour::Ok(2)), 1)
        .extract_photo(photo_request())
        .await;

    assert_eq!(spoofed.outcome, Outcome::Rejected as i32);
    assert_eq!(spoofed.faces_found, 2);
    assert_eq!(
        spoofed.extraction.unwrap().refusal,
        Decision::LivenessFailed as i32
    );
}

#[tokio::test]
async fn handlers_cover_extract_and_extract_photo_and_refuse_garbage() {
    let transport = InMemoryTransport::new();
    let worker = Arc::new(engine(LivenessVerdict::Live));

    for (subject, handler) in handlers(worker) {
        transport.serve(subject.name(), handler);
    }

    let garbage = bytes::Bytes::from_static(&[0xff, 0xff]);
    let extract_reply = transport
        .request(Subject::EXTRACT.name(), garbage.clone())
        .await
        .unwrap();
    let photo_reply = transport
        .request(Subject::EXTRACT_PHOTO.name(), garbage)
        .await
        .unwrap();
    let extract = ExtractResponse::decode(extract_reply).unwrap();
    let photo = ExtractPhotoResponse::decode(photo_reply).unwrap();

    assert_eq!(extract.outcome, Outcome::Rejected as i32);
    assert_eq!(extract.refusal, Decision::QualityRejected as i32);
    assert_eq!(photo.outcome, Outcome::Rejected as i32);
    assert_eq!(photo.photo_refusal, PhotoRefusal::ImageInvalid as i32);
}
