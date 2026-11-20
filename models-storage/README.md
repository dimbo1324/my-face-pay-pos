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

## Licence rule (owner, 2026-11-20, decision D-32)

A model may be used only when its author published the **weights** (not just the code)
under an explicit permissive licence — Apache-2.0, MIT or BSD — with no "research only" or
non-commercial reservation in the licence, the README or the model card. No licence, a
non-commercial licence or any doubt means the model is not used. We fine-tune only on our
own data, never on a public dataset with a non-commercial licence. The training data of a
published model is its author's responsibility; we record what the author says about it.
The check needs no lawyer: it is a reading of the primary source, recorded below with links.

## Licence register

| Model      | Purpose                               | Source                                                                          | Version                                  | SHA-256                                                            | Weights licence                                    | Status                                     |
| ---------- | ------------------------------------- | ------------------------------------------------------------------------------- | ---------------------------------------- | ------------------------------------------------------------------ | -------------------------------------------------- | ------------------------------------------ |
| YuNet      | face detection (terminal and server)  | OpenCV Zoo `face_detection_yunet`                                               | 2023mar                                  | `8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4` | MIT                                                | cleared                                    |
| SFace      | reference embedding, 128-dim (server) | OpenCV Zoo `face_recognition_sface`                                             | 2021dec                                  | `0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79` | Apache-2.0                                         | cleared with a caveat                      |
| AuraFace   | reference embedding (alternative)     | Hugging Face `fal/AuraFace-v1`, `glintr100.onnx`                                | v1                                       | not recorded: download failed                                      | Apache-2.0 (model card)                            | candidate, not downloaded                  |
| MiniFASNet | liveness (server)                     | GitHub `minivision-ai/Silent-Face-Anti-Spoofing`, `resources/anti_spoof_models` | weights of 2020-07-14 (commit `f679b7c`) | recorded in MVP step M2 with the ONNX conversion                   | Apache-2.0 (repository licence, weights inside it) | cleared (D-33), anti-spoofing weights only |

Verified 2026-11-05 from the licence files and model cards named above; YuNet, SFace and
MiniFASNet checked again on 2026-11-20 against the rule above.

### Caveats

- **YuNet**: the OpenCV Zoo README says "All files in this directory are licensed under
  MIT License", which covers the `.onnx` files (copyright Shiqi Yu).
- **SFace**: the OpenCV Zoo README says "All files in this directory are licensed under
  Apache 2.0 License"; the author contributed the model there. The original repository
  `zhongyy/SFace` has no licence file, and the SFace paper names CASIA-WebFace, VGGFace2
  and MS-Celeb-1M as training sets (research datasets; Microsoft withdrew MS-Celeb-1M in
  2019). By the rule the published Apache-2.0 licence decides; the training data is the
  author's responsibility, and the same holds for almost every open face-recognition model.
  Say so if a bank asks what the model was trained on. Identification quality must be
  measured in S8 on our own data.
- **MiniFASNet**: the repository is Apache-2.0 since 2020-06-28 (commit `ed12d89`); the two
  weight files `2.7_80x80_MiniFASNetV2.pth` and `4_0_0_80x80_MiniFASNetV1SE.pth` (about
  1.8 MB each) were added that day and updated on 2020-07-14 under that licence. The README
  marks this model "Open Source" and its more accurate model "Private" (not published), and
  has no research-only reservation. Training data are not described. Three issues from
  October–November 2026 (#146, #147, #150) ask the authors to confirm the weights' licence
  and data; none is answered, and the repository has had no push since 2023-10-03. Use only
  `resources/anti_spoof_models`: `resources/detection_model` is RetinaFace with InsightFace
  weights (non-commercial). Apache-2.0 obligations: ship the licence text and state that the
  weights were converted to ONNX. The model needs a crop wider than the face (scales 2.7 and
  4.0 of the face box), which the terminal already sends as the context image. Our own
  liveness model on terminal images is planned after the MVP.
- **AuraFace**: the card says it was trained on commercially usable data and its licence
  is Apache-2.0. The 261 MB weights could not be fetched (connection reset by the host
  on 2026-11-05), so no checksum or embedding dimension is recorded. Do not register it
  as usable before both are confirmed.
- Until MVP step M2 wires MiniFASNet in, the worker keeps answering `UNCERTAIN`, which the
  whole chain turns into a refusal.
- Excluded: InsightFace pretrained weights (non-commercial).
