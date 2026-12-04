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

| Model           | Purpose                                      | Source                                                                                                                  | Version               | SHA-256                                                                                                                                            | Weights licence                                    | Status                    |
| --------------- | -------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------- | ------------------------- |
| YuNet           | face detection (terminal and server)         | OpenCV Zoo `face_detection_yunet`                                                                                       | 2023mar               | `8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4`                                                                                 | MIT                                                | cleared                   |
| YuNet 320       | face detection, terminal only, 320x320 input | derived from the YuNet 2023mar file above by `onnx_resize.py` (input dims patched, weights unchanged)                   | 2023mar, input 320    | `b2d01a250cca379672329c222d29f60d790d3f3ae9f62ae1002f7c3ad090e48b`                                                                                 | MIT (same weights as YuNet)                        | cleared (derived)         |
| SFace           | reference embedding, 128-dim (server)        | OpenCV Zoo `face_recognition_sface`                                                                                     | 2021dec               | `0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79`                                                                                 | Apache-2.0                                         | cleared with a caveat     |
| AuraFace        | reference embedding (alternative)            | Hugging Face `fal/AuraFace-v1`, `glintr100.onnx`                                                                        | v1                    | not recorded: download failed                                                                                                                      | Apache-2.0 (model card)                            | candidate, not downloaded |
| MiniFASNet V2   | liveness (server), box x2.7                  | GitHub `minivision-ai/Silent-Face-Anti-Spoofing` at `b6d5f04`, `resources/anti_spoof_models/2.7_80x80_MiniFASNetV2.pth` | weights of 2020-07-14 | `.pth` `a5eb02e1843f19b5386b953cc4c9f011c3f985d0ee2bb9819eea9a142099bec0`, ONNX `1cb86b65b7e204950a10a868049e1012c0892f6f908dc93587f29cf3b3794419` | Apache-2.0 (repository licence, weights inside it) | cleared (D-33)            |
| MiniFASNet V1SE | liveness (server), box x4.0                  | same repository, `resources/anti_spoof_models/4_0_0_80x80_MiniFASNetV1SE.pth`                                           | weights of 2020-07-14 | `.pth` `84ee1d37d96894d5e82de5a57df044ef80a58be2b218b5ed7cdfd875ec2f5990`, ONNX `0a4539e34fd8428967614df33657edbc8ffc0404049104a22dc7eb1589f378a9` | Apache-2.0 (repository licence, weights inside it) | cleared (D-33)            |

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
  and data; as checked on 2026-11-20, none is answered and the repository has had no push since
  2023-10-03. Use only `resources/anti_spoof_models`: `resources/detection_model` is RetinaFace
  with InsightFace weights (non-commercial). Apache-2.0 obligations: ship the licence text and
  state that the weights were converted to ONNX. The model needs a crop wider than the face
  (scales 2.7 and 4.0 of the face box), which the terminal already sends as the context image.
  Our own liveness model on terminal images is planned after the MVP.
- **AuraFace**: the card says it was trained on commercially usable data and its licence
  is Apache-2.0. The 261 MB weights could not be fetched (connection reset by the host
  on 2026-11-05), so no checksum or embedding dimension is recorded. Do not register it
  as usable before both are confirmed.
- **MiniFASNet checksums**: the `.pth` checksums we computed on 2026-11-20 equal the ones a
  third party published in issue #147 of the authors' repository.

## Deriving YuNet 320 (terminal detector input)

The published YuNet file has a fixed 640x640 input; on the NEW9220 (4x Cortex-A53) it needs
510-600 ms per frame. `face_detection_yunet_2023mar_320.onnx` is the same file with the input
dims set to 320x320, the cell dimension of the twelve outputs cleared and the intermediate
`value_info` dropped; the weights and the graph are unchanged (derived: input dims patched,
weights unchanged; MIT as the source). It is registered in `models.json` with `derivedFrom`,
`inputSize` and the SHA-256 of the result, and `fetch_models.py` builds it from the verified
source with `onnx_resize.py` (standard library only, deterministic: two runs give the same bytes),
so the Android build needs nothing more than before. The terminal packages both files; a debug
setting chooses the size, a release build uses 320. Both outputs have the grids the decoder expects
(40, 20 and 10 cells per side at strides 8, 16 and 32). Tests:
`python -I -B -m unittest discover -s models-storage -p "test_*.py"`.

## Converting MiniFASNet to ONNX

The authors publish PyTorch weights, the worker runs ONNX. `models-storage/convert_to_onnx.py`
fetches the two `.pth` files (SHA-256 checked), loads them as plain tensors
(`weights_only`, so a weights file cannot run code), builds the networks from the reviewed
copy in `minifasnet/architecture.py` (Apache-2.0, licence and changes in that folder),
exports ONNX into `cache/` and checks each file against the SHA-256 under `conversions` in
`models.json`. It also checks the logits of a fixed synthetic input against
`services/biometric-worker/tests/fixtures/minifasnet_reference.json`; the worker's tests
compare their own inference of the ONNX files with the same numbers.

```text
python -m venv out/venv-models
out/venv-models/Scripts/python -m pip install --index-url https://download.pytorch.org/whl/cpu torch==2.15.0+cpu
out/venv-models/Scripts/python -m pip install -r models-storage/requirements-convert.txt
out/venv-models/Scripts/python -I models-storage/convert_to_onnx.py
```

On Linux the interpreter is `out/venv-models/bin/python`. The exact packages matter: another
PyTorch may write other bytes and fail the checksum. `--record` rewrites the checksums and the
reference; use it only for an intended change and commit both files.

Checked on 2026-11-20: two conversions in a row gave the same bytes; `tract` gives the same
logits as PyTorch (difference below 0.001); the authors' three sample photos (two attacks, one
live face) got the right verdicts end to end with YuNet. Not checked yet: the terminal's camera,
attacks with our own phones and printouts, the threshold.

- Excluded: InsightFace pretrained weights (non-commercial).
