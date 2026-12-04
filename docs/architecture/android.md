# Android Terminal App — Development, Certificates, Device Passport

What the app does is in [overview](overview.md); its payment flow in [payments](payments.md).

## Running the app in Android Studio

How to open the POS app, run it on an emulator or a terminal and look at the interface. No
server is needed to see the screens; payments and enrollment need a stand
([deployment](deployment.md), "Demo stand").

### What the machine needs

- Android Studio (a version that supports AGP 9 and `compileSdk = 37`); its SDK Manager holds
  platform 37, build tools and an emulator image.
- JDK 25 (Temurin). Set it as the Gradle JDK: Settings → Build, Execution, Deployment → Build
  Tools → Gradle → Gradle JDK → pick `jdk-25` (or `JAVA_HOME`). The embedded JetBrains runtime is
  not what the project builds with.
- `mobile-app/local.properties` with `sdk.dir=<path of the Android SDK>`. Android Studio writes it
  on the first open; the file is git-ignored. Written by hand, use forward slashes
  (`sdk.dir=C\:/Users/<you>/AppData/Local/Android/Sdk`): single backslashes are escapes in
  properties files and Gradle fails with "The filename, directory name, or volume label syntax is
  incorrect".

### Open and run

1. File → Open → the `mobile-app` folder (not the repository root). Wait for the Gradle sync.
2. Run configuration `app`, build variant `debug`.
3. Device: an emulator created in the Device Manager (the commands below assume an AVD named
   `POS-terminal`: API 29, 720x1280, the same shape as the POS terminal, its camera the laptop
   webcam) or a real terminal over `adb`. Press Run.

The same from a terminal (PowerShell, from the repository root), without opening the IDE:

```text
& "$env:ANDROID_HOME\emulator\emulator.exe" -avd POS-terminal
cd mobile-app
.\gradlew.bat installDebug
& "$env:ANDROID_HOME\platform-tools\adb.exe" shell am start -n com.company.pos/.MainActivity
```

`cargo xtask android-logs` copies the app's logs from the device into `out/logs/android/`.

### What to expect without a server

The debug build dials `https://10.0.2.2:8443/` (the host machine seen from the emulator) and
needs a terminal certificate. Without a stand the screens open, the camera runs, and a payment or
enrollment attempt ends with the service-unavailable screen: that is the designed fail-closed
behaviour, not a bug. Settings (the gear): currency, smile sensitivity and its switch, spoken
prompt, shift readiness (every build), diagnostics ("Проверить соединение"), and, in the debug
build, operator enrollment.

### Shift readiness

Settings → **Готовность смены** (Preparación del turno, Shift readiness) runs five checks at once,
each within 12 seconds, and shows a verdict per check and one for the terminal: ready, ready
with remarks, or not ready. It touches no payment, enrollment or face.

| Check            | What it does                                                                                | Fails when                                                                                                                | Warns when                                                                                        |
| ---------------- | ------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| Connection, mTLS | `GET /api/v1/health` over the real TLS setup; the exchange-rate request admits the terminal | no answer, no terminal certificate, a certificate expired, terminal unknown (401) or blocked (403), request refused (400) | answer over 1.5 s, a certificate within 30 days of its end, registration not confirmed (404, 503) |
| Clock            | the skew against the gateway's `serverTime`                                                 | more than 30 s, or not measurable                                                                                         | —                                                                                                 |
| Camera           | opens and closes the configured camera through Camera2; no frame is taken                   | no permission, no such camera, it does not open                                                                           | —                                                                                                 |
| Face model       | waits for the models, runs YuNet once on a blank frame                                      | YuNet missing, the inference fails                                                                                        | the inference takes over 400 ms, no MiniFASNet (the server decides liveness alone)                |
| Sound            | cue and speech volumes; the speech engine says a test phrase in the app language            | —                                                                                                                         | sound off, cue volume under 20 %, no voice                                                        |

The verdict cue plays at the end (silent when sound is off). The log gets one line per check
with its verdict and the names of its findings, never a certificate, host or key.

To point the app at a stand, build it with `deploy/stand/facepay-stand apk --host <address>` and
import the terminal certificate (next section).

### If something fails

- **"Unable to establish loopback connection"** while Gradle starts (Windows): the temp
  directory path is unusable for Unix-domain sockets. Create a short ASCII directory and give it
  to Gradle's JVM, either in `%USERPROFILE%\.gradle\gradle.properties`:

  ```text
  org.gradle.jvmargs=-Xmx4g -XX:+UseParallelGC -Dfile.encoding=UTF-8 -Djdk.net.unixdomain.tmpdir=C:\Users\<you>\.android\tmp
  ```

  or by setting `JAVA_TOOL_OPTIONS=-Djdk.net.unixdomain.tmpdir=C:\Users\<you>\.android\tmp`
  before starting Android Studio. `cargo xtask` does this itself.
- **Gradle sync cannot find the SDK**: check `sdk.dir` in `mobile-app/local.properties`.
- **"Unsupported class file major version"**: the Gradle JDK is not 25.
- **The emulator has no camera picture**: Extended controls → Camera → Front/Back camera →
  Webcam0, and allow the camera for the app on first start.

## Development certificate (debug builds only)

The gateway requires a client certificate (mTLS). A real terminal receives its identity at
provisioning; during development the debug build of the Android app imports a certificate
that the developer pushes with `adb`. The importer (`DevCertificateImporter`) exists only
in the `debug` source set; a release build contains an empty `DevStartup` and no importer.

### Steps

1. Produce the terminal certificate archive with the project PKI task (it writes a PKCS#12
   file and its password file):

   ```text
   cargo xtask pki terminal <terminal-id>
   ```

   The archive must use algorithms Android's PKCS#12 reader understands. Android 10 (the
   NEW9220) has no PBES2/PBKDF2 there, so `cargo xtask pki` writes the legacy profile
   (`pbeWithSHAAnd3-KeyTripleDES-CBC`, HMAC-SHA-1 MAC); an archive from elsewhere must be
   re-exported with legacy encryption (`openssl pkcs12 -export -legacy`).

2. Install the debug build, then put both files into the app's private `files/` directory.
   `adb push` cannot write there, so stage them in `/data/local/tmp` and copy with
   `run-as` (which works for debug builds only). In Git Bash set `MSYS_NO_PATHCONV=1` first,
   or it rewrites the device paths into Windows paths:

   ```text
   adb push dev-terminal.p12 /data/local/tmp/dev-terminal.p12
   adb push dev-terminal.p12.password /data/local/tmp/dev-terminal.p12.password
   adb shell run-as com.company.pos cp /data/local/tmp/dev-terminal.p12 files/dev-terminal.p12
   adb shell run-as com.company.pos cp /data/local/tmp/dev-terminal.p12.password files/dev-terminal.p12.password
   adb shell rm /data/local/tmp/dev-terminal.p12 /data/local/tmp/dev-terminal.p12.password
   ```

3. Restart the app (`adb shell am force-stop com.company.pos`, then launch it). On start
   the importer reads `files/dev-terminal.p12` with the password from
   `files/dev-terminal.p12.password`, installs the key and certificate chain into the
   AndroidKeyStore under the alias `facepay-terminal`, and deletes both files after a
   successful import.

4. Check the result with `cargo xtask android-logs`: look for
   `dev terminal certificate imported into the keystore`. A failure is logged with the
   exception type and message only; the password and key material are never logged. On
   failure the files stay in place so the cause can be fixed and the app restarted.

### Notes

- The gateway accepts only certificates signed by the terminal CA (`out/pki/terminal-ca.crt`,
  its `tls.client_ca_file`). A terminal certificate issued before the CA split must be re-issued
  with `pki terminal <id> --force`, imported again, and its new fingerprint registered in
  `terminals.certificate_fingerprint`. The app trusts `ca.crt` for the gateway's own certificate only because the build is given it (`out/pki/ca.crt` by default in a debug build, `-PgatewayCaFile` otherwise; see [pki](pki.md)).

- Delete the two files from `/data/local/tmp` as in step 2; they hold the terminal's key.
- Import again with new files whenever the certificate is reissued: the alias is replaced.
- The same keystore entry is used by the HTTP client for every call to the gateway; the
  client does not select an alias, it offers the single terminal identity it finds.
- Uninstalling the app removes the keystore entry.

## Look and brand assets

- Themes are a mode (dark or light) times an accent palette, chosen in the settings sheet.
  The default is the StreamPay palette in dark mode, built from the reference palette in
  `internal/docs/reference/2026-11-30-streampay-palette/`: a near-black indigo base (`#0B0A22`)
  deepened from the brand navy, the navy (`#241E6B`) on raised surfaces, the sky blue accent (`#A2D3F8`) running into the header blue (`#7899C5`)
  with navy labels on it. In light mode it is the site's `#F7F8FB` and white surfaces, navy text,
  the brand blue (`#507DB9`) into navy on buttons and the hero blue (`#3F60A0`) for thin accent
  text, which the brand blue cannot carry at AA. The six older colour accents stay selectable on
  the neutral base. Colours live in `ui/theme/` (`StreamPayColors.kt`, `Color.kt`);
  `ThemeContrastTest` holds every theme to WCAG contrast limits.
- The face oval on the payment screen is ringed by 72 short marks standing on its outside edge
  (`ScanRing.kt`). They light up from the top down both sides as the face aligns and close at the
  chin; their colour tells the state (accent, caution, success, refusal). While the server works
  a soft wave runs round the marks, and during verification a light line scans the face. Every
  mark is computed on the oval itself (`ScanPresentationTest`).
- The header shows the StreamPay wordmark: `streampay_logo_white.webp` on a dark theme,
  `streampay_logo_color.webp` on a light one (both trimmed, 144 px high, lossless WebP).
- With Spanish and the peso the amount card stands on `uruguay_flag_field.webp` (1600 x 615,
  WebP quality 80), cropped to fill and darkened by a scrim of 70-82 % of the night background;
  the card's content uses night colours so the digits stay white over the stripes and the sun.
- Asset provenance: `mobile-app/design-assets/README.md`.

## Device passport (stage S2)

Before choosing models, input size and camera, every test terminal gets a passport: the
facts that decide what the terminal can run. It is collected by one command, never typed by
hand:

```text
adb devices                          # the terminal must be listed as "device"
cargo xtask device-report            # or: --serial <id> when several are connected
```

Output, in `out/reports/devices/` (git-ignored; commit the reviewed passport under a new
`docs/architecture/devices/` folder):

- `<serial>.md` and `<serial>.json` — the parsed passport;
- `<serial>.raw-*.txt` — the raw `getprop`, `/proc/meminfo`, `/proc/cpuinfo`,
  `pm list features` and `dumpsys media.camera` output. The parsers are tested on sample
  text only; if a vendor ROM prints something else, the raw files are the truth.

The target device is the NEW9220 with 1 GB of RAM (customer, 2026-11-06); Mercado Pago terminals
are not supported separately, and the app must not be tied to one model. The terminal stays in
the customer's office (D-25); no passport has been collected yet.

### NEW9220 hardware (adb scan, 2026-12-04T19:05:12Z)

- Android 10 (API 29), Unisoc SL8541E, 4x Cortex-A53 up to 1.4 GHz, Mali-T820. ABI is
  `armeabi-v7a` / `armeabi` only (no 64-bit); about 0.9 GB of RAM, roughly 470 MB available.
- Screen 720x1280 at 320 dpi (360x640 dp), 50 Hz; the app area is 720x1184 (status bar 48 px,
  navigation bar 96 px). Earlier notes of 720x1440 were wrong.
- Two cameras, both `LIMITED`: front (id 1) is a fixed-focus 640x480 sensor, 30 fps, AE FPS
  ranges from [5,15] to [30,30]; back (id 0) is a 5 MP autofocus sensor with flash.
- Printer: the firmware shared library `com.pos.device` (service `pos.printer.service`). The
  manifest declares it with `<uses-library android:required="false"/>` and the app calls it by
  name (D-55), with no vendor jar in the build.

### Decisions the passport feeds

1. **Camera.** The customer films with the back camera (the cashier points the terminal, or it
   stands on a holder), so the customer may not see the screen: the app speaks the smile prompt
   and keeps a camera switch in settings.
2. **Input resolution.** Start with 640×480 at most 10 analysed frames per second (the
   current setting, `FrameAnalyzer`; a slower device analyses fewer). Raise it only if detection of small faces at the till distance
   fails in the benchmark; lower it first if CPU stays above 70 % or the device throttles.
3. **Runtime.** ONNX Runtime stays the default. NCNN and TFLite are benchmarked on the same
   device with the same model only if ONNX misses the latency budget in S5.
4. **Memory.** The app plus models must fit in the headroom left after Android and the
   vendor payment app; `ram_available_mb` of the idle device is the starting figure.
5. **Keystore.** `hardware_keystore` and `strongbox_keystore` decide where the device key
   for mTLS can live (stage S7): hardware-backed when present, software-backed with a
   recorded risk otherwise.

### Acceptance

S2 is complete when the NEW9220 passport is committed under `docs/architecture/devices/` and
the resolution, runtime and keystore decisions above are recorded in
`internal/docs/open-questions.md`.
