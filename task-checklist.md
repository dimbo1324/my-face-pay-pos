# Task: Android POS app — premium UI, es-UY/en/ru, UYU/USD, tests

## Preparation

+ Commit and push the S0 infrastructure to main (pre-push quick gate green)
+ Study the existing Kotlin app end to end

## Implementation

+ Domain: Currency (UYU default, USD), Money in minor units, MoneyFormatter per language, AppLanguage, AmountInput keypad logic, TerminalSettings
+ Settings persisted in SharedPreferences behind SettingsStore
+ Flow: cashier amount entry → face checkout → result (auto-close on success, retry/cancel on failure)
+ Languages: Uruguayan Spanish (default), English, Russian; live switch without camera restart
+ Design system: night palette with celeste accent, Manrope font, glass panels, rolling amount, animated scan ring, success burst, failure shake, aurora background
+ Sounds (synthesised, reproducible via tools/make_sounds.py) and haptics, mutable in settings
+ Settings sheet: language, currency, camera lens, sound, diagnostic face frame, version
+ Security clean-up: hard-coded token and placeholder certificate pin removed; backend URL and terminal identity from Gradle properties; HTTP bodies never logged
+ ABI filters: APK ships ARM only (x86_64 and x86 added in debug for emulators)
+ Adaptive checkout after the emulator test: amount card folds into a capsule when a face is found, invitation oval opens into the scanner, 900 ms hysteresis, "New sale" on success
+ Fixes from the emulator recording: result no longer ghosts over the camera, no flash of the scan screen on close, stable keypad height, kiosk mode restored after dialogs, frames and late answers ignored after close

## Verification

+ 114 JVM tests (Robolectric, Compose UI, MockWebServer): all green
+ Kover line coverage 99 % of testable code, verified at ≥ 95 % in the gate
+ Screenshot test renders every screen into out/screenshots/android/ (reviewed: layout fixed for 360 dp)
+ ktlint, Android lint, cargo xtask gate: green
- Not run on a physical terminal or emulator in this session: owner checks in Android Studio
- Camera, ONNX inference, YUV conversion and SoundPool are excluded from coverage (need a device)

## Completion

+ overview.md, ROADMAP.md, THIRD_PARTY_NOTICES updated
+ Committed on branch feat/android-premium-terminal
- Merge into main and push: waiting for the owner after the Android Studio check
