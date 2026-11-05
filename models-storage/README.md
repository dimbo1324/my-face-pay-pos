# Model Storage

Model files are **never committed** (`*.onnx`, `*.tflite`, `*.pt`, … are git-ignored).
They are downloaded by a script that verifies the SHA-256 below and placed in
`mobile-app/app/src/main/assets/models/` (terminal) or mounted into `biometric-worker`.

A model may be used only after the licence of its **weights** (not just its code) is
confirmed for closed commercial distribution.

## Licence register

| Model | Purpose | Where | Source | Version | SHA-256 | Weights licence | Verified by / date |
| ----- | ------- | ----- | ------ | ------- | ------- | --------------- | ------------------ |
| —     | —       | —     | —      | —       | —       | —               | —                  |

Candidates to evaluate (licences not yet verified): YuNet (detection), MiniFASNet
(liveness), AuraFace and SFace (embedding). Excluded: InsightFace pretrained weights
(non-commercial).
