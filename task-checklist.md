# Task: S5 — real face detection and aligned crop on the terminal

## Preparation

[ ] Orientation: ROADMAP S5, YuNet 2023mar output layout (fixed 640x640, strides 8/16/32)

## Implementation

[ ] YuNetDecoder: priors, box and 5 landmarks, score, NMS (pure Kotlin)
[ ] Letterbox mapping between the camera frame and the 640x640 input
[ ] FaceDetector runs YuNet through ONNX Runtime with the model preprocessing (BGR, raw 0..255); the fake centred-face fallback is removed
[ ] FaceAligner: similarity transform from 5 landmarks to the 112x112 template
[ ] BestShotSelector produces the aligned 112x112 crop

## Verification

[ ] JVM unit tests for the decoder, letterbox, alignment transform and selector
[ ] cargo xtask gate green (Android tests, lint, ktlint, coverage bound)

## Completion

[ ] Docs: ROADMAP S5 status, overview, open-questions
[ ] Committed on feat/s5-real-detection; merge into main and push after the owner's request (given)
