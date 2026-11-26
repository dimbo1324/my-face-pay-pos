use super::*;
use crate::testing::crop;

fn face(
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
) -> Detection {
    Detection {
        left,
        top,
        right,
        bottom,
        score: 0.9,
        landmarks: [0.0; 10],
    }
}

fn corners(patch: PatchBox) -> (u32, u32, u32, u32) {
    (patch.left, patch.top, patch.right, patch.bottom)
}

#[test]
fn the_box_widens_around_the_centre_of_the_face() {
    let middle = face(270.0, 190.0, 369.0, 289.0);

    assert_eq!(
        corners(PatchBox::around(&middle, 640, 480, 2.7).unwrap()),
        (185, 105, 455, 375)
    );
    assert_eq!(
        corners(PatchBox::around(&middle, 640, 480, 4.0).unwrap()),
        (120, 40, 520, 440)
    );
}

#[test]
fn a_box_that_sticks_out_is_moved_inside_and_a_large_one_shrinks_to_fit() {
    let at_the_edge = face(0.0, 190.0, 99.0, 289.0);
    let large = face(0.0, 0.0, 149.0, 149.0);

    assert_eq!(
        corners(PatchBox::around(&at_the_edge, 640, 480, 4.0).unwrap()),
        (0, 40, 400, 440)
    );
    assert_eq!(
        corners(PatchBox::around(&large, 200, 200, 4.0).unwrap()),
        (0, 0, 199, 199)
    );
}

#[test]
fn a_face_without_area_has_no_box() {
    assert_eq!(
        PatchBox::around(&face(10.0, 10.0, 8.0, 40.0), 640, 480, 2.7),
        None
    );
}

#[test]
fn sampling_lays_out_bgr_planes_of_raw_values() {
    let image = RgbImage::from_pixel(160, 120, image::Rgb([10, 20, 30]));
    let patch = PatchBox::around(&face(40.0, 30.0, 79.0, 69.0), 160, 120, 2.7).unwrap();
    let planar = patch.sample(&image);
    let plane = PATCH_SIDE * PATCH_SIDE;

    assert_eq!(planar.len(), 3 * plane);
    assert!(
        planar[..plane]
            .iter()
            .all(|value| (*value - 30.0).abs() < f32::EPSILON)
    );
    assert!(
        planar[plane..2 * plane]
            .iter()
            .all(|value| (*value - 20.0).abs() < f32::EPSILON)
    );
    assert!(
        planar[2 * plane..]
            .iter()
            .all(|value| (*value - 10.0).abs() < f32::EPSILON)
    );
}

#[test]
#[allow(clippy::cast_possible_truncation, reason = "a test image of 80x80")]
fn a_box_of_exactly_80_pixels_is_copied_pixel_for_pixel() {
    let image = RgbImage::from_fn(80, 80, |x, y| image::Rgb([(x * 3) as u8, (y * 3) as u8, 0]));
    let patch = PatchBox {
        left: 0,
        top: 0,
        right: 79,
        bottom: 79,
    };
    let planar = patch.sample(&image);
    let plane = PATCH_SIDE * PATCH_SIDE;

    assert!(
        (planar[2 * plane + 5] - 15.0).abs() < f32::EPSILON,
        "red of x = 5"
    );
    assert!(
        (planar[plane + 7 * PATCH_SIDE] - 21.0).abs() < f32::EPSILON,
        "green of y = 7"
    );
}

#[derive(Debug)]
struct Faces(Result<Vec<Detection>, ()>);

impl Detector for Faces {
    fn detect(
        &self,
        _image: &RgbImage,
    ) -> Result<Vec<Detection>, ModelError> {
        self.0
            .clone()
            .map_err(|()| ModelError::Inference("detector failed".to_owned()))
    }
}

/// Finds a face only in an image wider than `min_width`, as `YuNet` finds a large face only
/// once it is made smaller.
#[derive(Debug)]
struct OnlyOnCanvas {
    min_width: u32,
    seen: std::sync::Mutex<Vec<u32>>,
}

impl Detector for OnlyOnCanvas {
    fn detect(
        &self,
        image: &RgbImage,
    ) -> Result<Vec<Detection>, ModelError> {
        self.seen.lock().unwrap().push(image.width());

        Ok(if image.width() > self.min_width {
            vec![face(130.0, 90.0, 189.0, 149.0)]
        } else {
            Vec::new()
        })
    }
}

#[test]
fn a_face_too_large_for_the_detector_is_found_on_a_bigger_canvas() {
    let detector = Arc::new(OnlyOnCanvas {
        min_width: 320,
        seen: std::sync::Mutex::new(Vec::new()),
    });
    let liveness = MiniFasLiveness::new(
        Arc::clone(&detector) as Arc<dyn Detector>,
        vec![MiniFasPatch::new(2.7, fixed(Ok([0.0, 6.0, 0.0])))],
        0.8,
    )
    .unwrap();
    let result = liveness
        .check(&LivenessInput {
            aligned: &crop(1),
            context: Some(&view()),
        })
        .unwrap();

    assert_eq!(result.verdict, LivenessVerdict::Live as i32);
    assert_eq!(*detector.seen.lock().unwrap(), vec![320, 640]);
}

#[derive(Debug)]
struct Fixed(Result<[f32; CLASSES], ()>, std::sync::atomic::AtomicUsize);

impl PatchClassifier for Fixed {
    fn logits(
        &self,
        planar: &[f32],
    ) -> Result<[f32; CLASSES], ModelError> {
        assert_eq!(planar.len(), 3 * PATCH_SIDE * PATCH_SIDE);
        self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

        self.0
            .map_err(|()| ModelError::Inference("model failed".to_owned()))
    }
}

fn fixed(logits: Result<[f32; CLASSES], ()>) -> Arc<Fixed> {
    Arc::new(Fixed(logits, std::sync::atomic::AtomicUsize::new(0)))
}

fn check(
    faces: Result<Vec<Detection>, ()>,
    logits: [Result<[f32; CLASSES], ()>; 2],
    context: Option<&RgbImage>,
) -> Result<LivenessResult, ModelError> {
    let liveness = MiniFasLiveness::new(
        Arc::new(Faces(faces)),
        vec![
            MiniFasPatch::new(2.7, fixed(logits[0])),
            MiniFasPatch::new(4.0, fixed(logits[1])),
        ],
        0.8,
    )
    .unwrap();

    liveness.check(&LivenessInput {
        aligned: &crop(1),
        context,
    })
}

fn view() -> RgbImage {
    RgbImage::from_pixel(320, 240, image::Rgb([100, 100, 100]))
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the shape the scripted detector answers with"
)]
fn one_face() -> Result<Vec<Detection>, ()> {
    Ok(vec![face(130.0, 90.0, 189.0, 149.0)])
}

#[test]
fn both_networks_sure_of_a_live_face_make_it_live() {
    let result = check(
        one_face(),
        [Ok([0.0, 6.0, 0.0]), Ok([0.0, 5.0, 0.0])],
        Some(&view()),
    )
    .unwrap();

    assert_eq!(result.verdict, LivenessVerdict::Live as i32);
    assert!(result.score > 0.8);
    assert_eq!(result.model_id, "minifasnet");
}

#[test]
fn a_live_winner_below_the_threshold_is_uncertain_and_another_winner_is_a_spoof() {
    let unsure = check(
        one_face(),
        [Ok([0.0, 1.0, 0.0]), Ok([0.0, 1.0, 0.0])],
        Some(&view()),
    )
    .unwrap();
    let spoof = check(
        one_face(),
        [Ok([5.0, 0.0, 0.0]), Ok([0.0, 1.0, 0.0])],
        Some(&view()),
    )
    .unwrap();

    assert_eq!(unsure.verdict, LivenessVerdict::Uncertain as i32);
    assert_eq!(spoof.verdict, LivenessVerdict::Spoof as i32);
}

#[test]
fn no_wide_view_or_no_face_in_it_is_uncertain() {
    let live = [Ok([0.0, 9.0, 0.0]), Ok([0.0, 9.0, 0.0])];

    for result in [
        check(one_face(), live, None).unwrap(),
        check(Ok(Vec::new()), live, Some(&view())).unwrap(),
    ] {
        assert_eq!(result.verdict, LivenessVerdict::Uncertain as i32);
        assert!(result.score.abs() < f32::EPSILON);
    }
}

#[test]
fn a_failing_detector_or_network_is_an_error_never_a_verdict() {
    let live = [Ok([0.0, 9.0, 0.0]), Ok([0.0, 9.0, 0.0])];

    assert!(check(Err(()), live, Some(&view())).is_err());
    assert!(check(one_face(), [Ok([0.0, 9.0, 0.0]), Err(())], Some(&view())).is_err());
    assert!(
        check(
            one_face(),
            [Ok([0.0, f32::NAN, 0.0]), Ok([0.0, 9.0, 0.0])],
            Some(&view())
        )
        .is_err()
    );
}

#[test]
fn the_largest_face_is_the_customer() {
    let faces = [
        face(0.0, 0.0, 30.0, 30.0),
        face(50.0, 50.0, 150.0, 150.0),
        face(200.0, 0.0, 240.0, 40.0),
    ];

    assert!((MiniFasLiveness::largest(&faces).unwrap().left - 50.0).abs() < f32::EPSILON);
    assert!(MiniFasLiveness::largest(&[]).is_none());
}

#[test]
fn a_threshold_outside_zero_to_one_or_no_network_is_refused() {
    let detector: Arc<dyn Detector> = Arc::new(Faces(one_face()));

    for threshold in [
        0.0,
        1.0,
        -0.5,
        1.0001,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        let patches = vec![MiniFasPatch::new(
            2.7,
            fixed(Ok([0.0; CLASSES])) as Arc<dyn PatchClassifier>,
        )];

        assert!(MiniFasLiveness::new(Arc::clone(&detector), patches, threshold).is_err());
    }

    assert!(MiniFasLiveness::new(detector, Vec::new(), 0.8).is_err());
}

#[test]
fn exact_threshold_boundary_is_live_and_one_ulp_above_is_uncertain() {
    facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

    let logits = [0.0, 2.0, 0.0];
    let exact = MiniFasLiveness::softmax(logits)[LIVE_CLASS];
    let above = f32::from_bits(exact.to_bits() + 1);
    let detector: Arc<dyn Detector> = Arc::new(Faces(one_face()));
    let at_limit = MiniFasLiveness::new(
        Arc::clone(&detector),
        vec![MiniFasPatch::new(2.7, fixed(Ok(logits)))],
        exact,
    )
    .unwrap();
    let just_below = MiniFasLiveness::new(
        detector,
        vec![MiniFasPatch::new(2.7, fixed(Ok(logits)))],
        above,
    )
    .unwrap();
    let view = view();
    let aligned = crop(1);
    let input = LivenessInput {
        aligned: &aligned,
        context: Some(&view),
    };
    let pass = at_limit.check(&input).unwrap();
    let fail = just_below.check(&input).unwrap();

    assert_eq!(pass.verdict, LivenessVerdict::Live as i32);
    assert!((pass.score - exact).abs() < f32::EPSILON);
    assert_eq!(fail.verdict, LivenessVerdict::Uncertain as i32);
    assert!((fail.score - exact).abs() < f32::EPSILON);
}

#[test]
fn non_finite_logits_always_return_model_error() {
    facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

    let view = view();

    for bad in [
        [f32::NAN, 0.0, 0.0],
        [0.0, f32::NAN, 0.0],
        [0.0, 0.0, f32::NAN],
        [0.0, f32::INFINITY, 0.0],
        [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY],
    ] {
        let err = check(one_face(), [Ok(bad), Ok([0.0, 6.0, 0.0])], Some(&view));

        assert!(matches!(err, Err(ModelError::Inference(_))), "{bad:?}");
    }
}

#[test]
fn tie_between_live_class_and_class_two_is_spoof() {
    facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

    let detector: Arc<dyn Detector> = Arc::new(Faces(one_face()));
    let liveness = MiniFasLiveness::new(
        detector,
        vec![MiniFasPatch::new(2.7, fixed(Ok([0.0, 5.0, 5.0])))],
        0.4,
    )
    .unwrap();
    let view = view();
    let aligned = crop(1);
    let result = liveness
        .check(&LivenessInput {
            aligned: &aligned,
            context: Some(&view),
        })
        .unwrap();

    assert_eq!(result.verdict, LivenessVerdict::Spoof as i32);
}

#[derive(Debug)]
struct OutOfBoundsOnCanvas;

impl Detector for OutOfBoundsOnCanvas {
    fn detect(
        &self,
        image: &RgbImage,
    ) -> Result<Vec<Detection>, ModelError> {
        Ok(if image.width() > 320 {
            vec![face(400.0, 10.0, 480.0, 90.0)]
        } else {
            Vec::new()
        })
    }
}

#[test]
fn canvas_fallback_ignores_faces_outside_original_view_bounds() {
    facepay_platform::testing::TestLogging::install(env!("CARGO_CRATE_NAME"));

    let liveness = MiniFasLiveness::new(
        Arc::new(OutOfBoundsOnCanvas),
        vec![MiniFasPatch::new(2.7, fixed(Ok([0.0, 9.0, 0.0])))],
        0.8,
    )
    .unwrap();
    let view = view();
    let aligned = crop(1);
    let result = liveness
        .check(&LivenessInput {
            aligned: &aligned,
            context: Some(&view),
        })
        .unwrap();

    assert_eq!(result.verdict, LivenessVerdict::Uncertain as i32);
    assert!(result.score.abs() < f32::EPSILON);
}
