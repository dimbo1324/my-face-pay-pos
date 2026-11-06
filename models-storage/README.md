# Model Storage

Model files are **never committed** (`*.onnx`, `*.tflite`, `*.pt`, … are git-ignored).
`python -I models-storage/fetch_models.py` downloads the registered files into
`models-storage/cache/` and verifies the SHA-256 below; a file with a wrong checksum is
deleted. From there they are mounted into `biometric-worker` (server) or packaged into the
APK (terminal).

`models-storage/models.json` is the machine-readable form of the register: file name, URL
and SHA-256. Both `fetch_models.py` and the Android build read it, so a checksum is
changed in `models.json` and in the register table below in the same commit. The Android
build (`mobile-app/gradle/models.gradle.kts`) packages every entry that has an
`androidAsset` into the generated assets of each variant, fetching the file when the
cache lacks it and failing the build on a missing or mismatching checksum. Nobody copies
a model into `src/main/assets` by hand.

A model may be used only after the licence of its **weights** (not just its code) is
confirmed for closed commercial distribution.

## Licence register

| Model      | Purpose                               | Source                                           | Version | SHA-256                                                            | Weights licence                             | Status                         |
| ---------- | ------------------------------------- | ------------------------------------------------ | ------- | ------------------------------------------------------------------ | ------------------------------------------- | ------------------------------ |
| YuNet      | face detection (terminal)             | OpenCV Zoo `face_detection_yunet`                | 2023mar | `8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4` | MIT                                         | cleared                        |
| SFace      | reference embedding, 128-dim (server) | OpenCV Zoo `face_recognition_sface`              | 2021dec | `0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79` | Apache-2.0                                  | cleared with a caveat          |
| AuraFace   | reference embedding (alternative)     | Hugging Face `fal/AuraFace-v1`, `glintr100.onnx` | v1      | not recorded: download failed                                      | Apache-2.0 (model card)                     | candidate, not downloaded      |
| MiniFASNet | liveness                              | Silent-Face-Anti-Spoofing                        | —       | —                                                                  | code Apache-2.0, weights licence not stated | **not usable** until confirmed |

Verified 2026-11-05 from the licence files and model cards named above.

### Caveats

- **SFace**: the OpenCV Zoo licence file is Apache-2.0, but the model card does not state
  the training dataset. Closed commercial use rests on that licence alone; ask the
  partner's counsel to accept it before a release. Identification quality must be
  measured in S8 on our own data.
- **AuraFace**: the card says it was trained on commercially usable data and its licence
  is Apache-2.0. The 261 MB weights could not be fetched (connection reset by the host
  on 2026-11-05), so no checksum or embedding dimension is recorded. Do not register it
  as usable before both are confirmed.
- **MiniFASNet**: no weights licence found. Server liveness therefore has no model yet;
  the worker keeps answering `UNCERTAIN`, which the whole chain turns into a refusal.
- Excluded: InsightFace pretrained weights (non-commercial).
