# Task: S5 — real face detection and aligned crop on the terminal

## Preparation

+ Orientation: ROADMAP S5, YuNet 2023mar output layout read from the model (fixed 640x640, strides 8/16/32)

## Implementation

+ YuNetDecoder: box, 5 landmarks, score, NMS (pure Kotlin)
+ Letterbox mapping between the camera frame and the 640x640 input
+ FaceDetector runs YuNet through ONNX Runtime (BGR, raw 0..255); the fake centred-face fallback is removed
+ FaceAligner: similarity transform from 5 landmarks to the 112x112 ArcFace template
+ BestShotSelector produces the aligned 112x112 crop

## Verification

+ JVM unit tests: decoder, letterbox, transform (identity, scale, rotation, degenerate), crop size
- Not verified: detection on a real camera or device; pixel content after the warp (Robolectric canvas does not apply the matrix, so that assertion was dropped); speed on the A53
- No tests for FaceDetector itself and BestShotSelector (ONNX and Bitmap code, excluded from coverage as before)
+ Android tests, ktlint, lint green; full gate result below in the final report

## Debt recorded

- YuNet asset must be copied to mobile-app/app/src/main/assets/models/ by hand; no automatic step yet
- On-device embedder and liveness stubs and ImageUtils.cropFaceRegion are still present (S6)
- DEMO_MODE build field is now unused by the detector

## Completion

+ Docs: ROADMAP S5 status
+ Committed on feat/s5-real-detection
