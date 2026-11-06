# Device passport and hardware decisions (stage S2)

Before choosing models, input size and camera, every test terminal gets a passport: the
facts that decide what the terminal can run. It is collected by one command, never typed by
hand:

```text
adb devices                          # the terminal must be listed as "device"
cargo xtask device-report            # or: --serial <id> when several are connected
```

Output, in `out/reports/devices/` (git-ignored, copy the final passport into
`docs/architecture/devices/` once reviewed):

- `<serial>.md` and `<serial>.json` — the parsed passport;
- `<serial>.raw-*.txt` — the raw `getprop`, `/proc/meminfo`, `/proc/cpuinfo`,
  `pm list features` and `dumpsys media.camera` output. The parsers are tested on sample
  text only; if a vendor ROM prints something else, the raw files are the truth.

Collect it separately for the red NEW9220 and the yellow Mercado Pago terminal: never copy
the facts of one onto the other.

## What the owner still has to provide

| Item                                 | Why it matters                                |
| ------------------------------------ | --------------------------------------------- |
| USB debugging enabled, cable         | `adb` access                                  |
| Which NEW9220 SKU (RAM 1 or 2 GB)    | memory headroom for models                    |
| How the terminal stands at the till  | decides front or back camera                  |
| Whether APKs may be installed freely | OEM restrictions on installs, background work |

## Decisions the passport feeds

1. **Camera.** Front is preferred when it is at least 2 MP and autofocus-independent
   (the customer sees the screen and positions the face). Use the back camera only when
   the terminal faces the customer without a screen they can read; then add an audible
   cue. The app already has a camera switch in settings; the choice is recorded here.
2. **Input resolution.** Start with 640×480 at about 6.7 analysed frames per second (the
   current setting). Raise it only if detection of small faces at the till distance
   fails in the benchmark; lower it first if CPU stays above 70 % or the device throttles.
3. **Runtime.** ONNX Runtime stays the default. NCNN and TFLite are benchmarked on the same
   device with the same model only if ONNX misses the latency budget in S5.
4. **Memory.** The app plus models must fit in the headroom left after Android and the
   vendor payment app; `ram_available_mb` of the idle device is the starting figure.
5. **Keystore.** `hardware_keystore` and `strongbox_keystore` decide where the device key
   for mTLS can live (stage S7): hardware-backed when present, software-backed with a
   recorded risk otherwise.

## Acceptance

S2 is complete when both passports exist in `docs/architecture/devices/`, the camera and
resolution decisions above are recorded in `docs/__arch__/open-questions.md`, and the
open hardware questions to the customer (SKU, mounting) are answered.
