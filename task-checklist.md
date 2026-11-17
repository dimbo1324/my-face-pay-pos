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

## Г-17: the primary face

[+] PrimaryFacePolicy: the customer is the largest face (not the most confident one); a second face with at least 40 percent of its area refuses the frame; small faces far away are ignored; nobody in the frame is NoFace. The ratio is a starting value
[+] Pipeline: a refused frame yields PipelineResult.SeveralPeople, the best-shot candidates collected meanwhile are discarded and nothing is sent; the ViewModel shows a new hint ONE_PERSON (strings in Spanish, English and Russian, new icon) and returns to guiding as soon as one face remains
[+] 10 policy tests (including the limit just above and just below) and 2 ViewModel tests; the whole suite of 259 Android unit tests, lint and ktlint pass
[-] Not done: the audit also asked that the face intersect a central zone; the existing hint and the best-shot selector already demand a centred face before a shot is taken, so it was not duplicated
[-] Not done: the number of faces is not sent to the server (a contract change, to agree first)
[-] The 40 percent ratio is not calibrated; it needs people standing behind a customer in the office

## Г-31: the result of a cancelled attempt in a new sale

[+] Reproduced first: three new ViewModel tests failed on the old code (the late answer charged the next sale, the identification request was not aborted, the new attempt got no frames)
[+] Fix: an attempt counter; an identification that belongs to an earlier attempt is dropped; the identification request runs as its own job and is cancelled on cancel and on a new attempt; the amount and the identification id are taken when the attempt starts, not when the answer arrives; late frame errors of an old attempt no longer touch the new one
[+] Deliberately not cancelled: the sale, the write of the pending record and its clearing. Aborting those would leave an approved sale marked unresolved; they cannot start once a cancel is possible (a held charge locks cancel)
[+] All 262 Android unit tests pass
[-] Not verified on a device or against the real gateway; a frame that was in the detector when the attempt changed still finishes its inference (the model call cannot be interrupted) and its result is dropped

## Г-30: a wrong terminal clock is told apart from a replay

[+] GatewayClockMonitor measures the gateway's time through GET /api/v1/health (no nonce or timestamp needed), takes the middle of the round trip, and classifies the skew against 30 seconds (half of the window the gateway enforces); unreachable gateway, an error status or a garbled time leave the status Unknown and block nothing
[+] Measured at app start (MainActivity) and at the start of every attempt; a clock already known wrong holds the frames back until it is measured again, so no face is sent to be refused; a wrong clock found at the start ends the attempt with a new failure CLOCK_WRONG (title and subtitle in Spanish, English and Russian)
[+] The 409 that the gateway uses for both a repeated nonce and an expired timestamp is re-checked against the clock: a wrong clock is reported as such, a clock in sync stays a replay
[+] The clock is never corrected silently: that would defeat the window the gateway enforces
[+] 8 monitor tests and 5 ViewModel tests; the whole Android suite, lint and ktlint pass
[-] The screen does not show the number of seconds (the failure texts are plain resources); the number is logged and goes to the diagnostics screen
[-] Not done from the audit: reading the Problem body of the response (request_replayed, idempotency_key_reused, terminal_unauthorized, terminal_forbidden) to tell them apart; payments still treat every 4xx as unconfirmed (AND-03, not in this task)
[-] Not verified against the real gateway or a device with a wrong clock
[-] PaymentViewModel takes the monitor as an optional parameter (the default measures nothing); only MainActivity constructs it in production

## Г-32: the diagnostics screen

[+] A screen opened from the settings sheet of a debug build only (the entry and the ViewModel exist only when the build is a debug one): version, gateway host, whether the terminal identity is in the Keystore, whether a gateway CA is set in the build, the number of pins, the clock against the gateway, the connection check, whether the detector and the liveness models are loaded, the last camera frame layout, the time per pipeline step, and the unresolved sale
[+] ConnectionProbe: GET /api/v1/health over the real TLS configuration; a failure is named by what happened (certificate not trusted, pin or host mismatch, TLS handshake, unreachable, timeout, HTTP status) and the message of the exception is never kept, because it can carry a host and a certificate subject
[+] Resetting an unresolved sale: debug builds only, two steps, a warning that the customer may have paid, a WARN line in the log; a release build and a single call do nothing
[+] Strings in Spanish, English and Russian; 17 new tests (probe 8, view model 9); the whole Android suite (291 tests), lint and ktlint pass
[+] Compose tests of the screen (every row, the reset steps, the three languages) and of the way in from the settings sheet through the Dialog, run under Robolectric; the layout on a real display is still unseen
[-] Not done (AND-15): an explicit error state on the checkout when the camera or a model fails; the diagnostics only report it
[-] Not done: the pipeline timings show only after frames were analysed; the camera permission and the camera binding state are not reported
[-] The reset button helps the audit's AND-03 case for a demo; the real fix (reading the Problem body and telling a final 4xx from an unconfirmed sale) is still open

## Coverage gate

[+] The first gate run on this branch failed on the Kover line coverage rule (91.0 percent against 95): the diagnostics screen had no tests. It was covered with tests, not excluded from the report (the audit item AND-29 criticises exactly that); the rule now passes. The diagnostics model no longer reads the pipeline when it is created (so the models are not loaded early), and the AppContainer reads it lazily
[-] I reported the first gate run as green before reading its summary, which showed the Android stage red; it was corrected the same turn
