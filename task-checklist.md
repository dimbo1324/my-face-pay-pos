# Task: Android terminal blockers — Г-04, Г-17, Г-31, Г-30, Г-32

Owner instruction 2026-11-16: implement Г-04 (frame conversion, reused buffers, stage timings),
Г-17 (primary face), Г-30, Г-31, Г-32 from start to end. One branch feat/android-terminal-blockers
from main, one commit per item; no merge into main and no push until the owner asks.
`+` done, `-` not done or partly done.

## Г-04: frame conversion, buffers, timings

[+] YuvConverter: YUV_420_888 to ARGB in one pass with the row stride of the luma and the row and pixel strides of the chroma, rotation applied on the way, into a reused buffer; no NV21, no JPEG round trip
[+] FrameBuffers (one int buffer per pipeline); the detector reuses its canvas bitmap, its pixel array and a direct float buffer, scales in the draw call (no intermediate bitmap) and serialises inference
[+] StageTimings: convert, detect, best shot, liveness over the last 30 frames; the camera frame layout is logged when it changes, the timings every 30 frames
[+] 13 JVM tests: padded and tight strides give the same picture, planar and interleaved chroma agree, every quarter turn, colours, refusals, buffer reuse, timing statistics
[-] Not verified on a device: whether the real camera of the NEW9220 has a row stride wider than the width, what the real timings are, and that the memory per frame fell; the numbers (about 16 MB per frame before) are the audit's count of buffer sizes, not a measurement
[-] BestShotSelector and the sharpness score still allocate per candidate (see AND-07)
