# Running the terminal app in Android Studio

How to open the POS app, run it on an emulator or a terminal and look at the interface. No
server is needed to see the screens; payments and enrollment need a stand
([demo-stand](demo-stand.md)).

## What the machine needs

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

## Open and run

1. File → Open → the `mobile-app` folder (not the repository root). Wait for the Gradle sync.
2. Run configuration `app`, build variant `debug`.
3. Device: the emulator `POS-terminal` (API 29, 720x1280, the same shape as the POS terminal; its
   camera is the laptop webcam) or a real terminal over `adb`. Press Run.

The same from a terminal (PowerShell, from the repository root), without opening the IDE:

```text
& "$env:ANDROID_HOME\emulator\emulator.exe" -avd POS-terminal
cd mobile-app
.\gradlew.bat installDebug
& "$env:ANDROID_HOME\platform-tools\adb.exe" shell am start -n com.company.pos/.MainActivity
```

`cargo xtask android-logs` copies the app's logs from the device into `out/logs/android/`.

## What to expect without a server

The debug build dials `https://10.0.2.2:8443/` (the host machine seen from the emulator) and
needs a terminal certificate. Without a stand the screens open, the camera runs, and a payment or
enrollment attempt ends with the service-unavailable screen: that is the designed fail-closed
behaviour, not a bug. Settings (the gear): currency, smile sensitivity and its switch, spoken
prompt, diagnostics ("Проверить соединение"), and, in the debug build, operator enrollment.

To point the app at a stand, build it with `deploy/stand/facepay-stand apk --host <address>` and
import the terminal certificate ([terminal-dev-certificate](terminal-dev-certificate.md)).

## If something fails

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
