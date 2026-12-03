# newpos-android: third-party sources kept for study

The customer's (StreamPay) card-payment app for NEWPOS terminals, Gradle root project `SM3000`,
package `com.pos`. Its GitLab origin is `gitlab.streampay.local/pos/newpos-android`. The owner
received the archive `newpos-android-main` on 2026-12-03 and asked for it to be kept here and
integrated later. The analysis and the integration plan are in Russian in
`internal/docs/newpos-android.md`.

## Status

- Not part of the build: no Gradle, Cargo or CI step uses this directory. It does not compile
  as it stands, because the `paysdk` module named in `settings.gradle` was not in the archive
  and the binaries listed below were left out.
- The house rules do not apply here. The gate's style checks, the formatters and the
  entry-point check skip `internal/vendor/`; the code keeps its original shape.
- Nothing in it may be copied into `mobile-app/` or a service as is. See the security findings
  in the analysis document first.

## Changes against the archive

The text files are byte for byte as received, with two exceptions. Git stores them with LF
line endings (`.gitattributes`). In
`app/src/main/java/com/pos/core/config/Config.kt` the following were replaced:

| Where                                                  | Was             | Now                 |
| ------------------------------------------------------ | --------------- | ------------------- |
| `DEFAULT_CONFIG`, user `Maintenance`: three passwords  | MD5 hashes      | `REDACTED-MD5-HASH` |
| `DEFAULT_CONFIG_DEMO`: user login                      | a personal name | `REDACTED-LOGIN`    |
| `DEFAULT_CONFIG_DEMO`: three passwords                 | MD5 hashes      | `REDACTED-MD5-HASH` |
| `DEFAULT_CONFIG_DEMO`: `transHostIp`                   | a public IPv4   | `REDACTED-HOST`     |

One of the removed hashes is the unsalted MD5 of `123456`. Treat all of them as compromised:
the customer should change these passwords.

## Binaries not committed

Closed-source vendor libraries and EMV kernels have no licence in the archive. They stay
outside git until the licence question is settled. The repository also ignores `*.so`. The
owner keeps the original archive. SHA-256 of each file left out:

| File                                    | Bytes   | SHA-256                                                            |
| --------------------------------------- | ------- | ------------------------------------------------------------------ |
| `app/libs/bypay.aar`                    | 151455  | `eadcb4d525090f901a954ebeb84c370b5c10463fb3bcb6fa772c1c39ea79e3f1` |
| `app/libs/javaini.jar`                  | 29458   | `186e141b939b2b13011b742e26b0ef2035ab01c229a72c1cb97969bf1a7928ba` |
| `app/libs/libpboc.jar`                  | 54949   | `184968f543a865f93f7d683a6314e115feb49130f5bfd1ebb56450497e05351e` |
| `app/libs/relinker-1.4.4.aar`           | 27400   | `dc46166f7243d299a9b712bd5c8284c465ed6ab5a0096e8bf3ffeb36634c6f73` |
| `app/libs/sdk.jar`                      | 85217   | `5c474174a0a8fe4a9cda5dba8ea0b277c09bcc05f0ce3f66d202f2a5e1b9041b` |
| `app/src/main/assets/libAMEX.so`        | 34020   | `c6d5d162158325c9e657bf364f22ec2c28bfaefc112e66fd20d2d453b41d21ce` |
| `app/src/main/assets/libCPACE.so`       | 30196   | `aa7672f45a91d3b08ef466bead759e3d1e62aedae4efac25d9621a2e5e478874` |
| `app/src/main/assets/libDiscover.so`    | 46256   | `56deb1f6a6a09eb7ea4b92d77a5b983665958caa84cf5cfb85a07a75b31dee57` |
| `app/src/main/assets/libDiscoverContact.so` | 29872 | `9ed3667c9f4bf2683347fbcd6f51b40fdf924bbeb9ed7a6b7d78c78383f8e985` |
| `app/src/main/assets/libEFTPOS.so`      | 21680   | `1b0c8218feaf0fa71a08b59719bf14ad5d7c613dc8517a945146974a8e37ea55` |
| `app/src/main/assets/libEMVL2.so`       | 29872   | `158ab71bdd81a4e0fbd1c630297b1aa52b1bbc02c223a36dc4879ef57fbbf382` |
| `app/src/main/assets/libEmvFw.so`       | 119984  | `6ea6513d44f0f1a1e1336115a6491abbeec88327eaec0d44f0ee137b7cda1df3` |
| `app/src/main/assets/libEntryPoint.so`  | 50296   | `e250d9cea81c1730df3c402f1e1c93ac10b170516b47e995c017d763edd17a17` |
| `app/src/main/assets/libInterac.so`     | 25776   | `b8aa21f69bf2a6f6156801b008194584b85289a3571e4bda8650e70b5d8c6e8d` |
| `app/src/main/assets/libJCB.so`         | 42504   | `b649d2778b109fca6cd0e0aa02c98b3449d0455511b696cb02e2ee8542aa774e` |
| `app/src/main/assets/libMIR.so`         | 43108   | `7a0d0c4e70d6620d2798516fe9944b7b87f72b0a8cf5325cb06cc830170dbff5` |
| `app/src/main/assets/libNSICC.so`       | 21624   | `1f744034a2689660c12cc27b07b202c9ed9bf3021b25c9aa62400a0108ee89f6` |
| `app/src/main/assets/libPURE.so`        | 50452   | `907e66b3d6e3c6df6114c78fe180a0d3812ce49dacdf6c08627968cd5d8a0156` |
| `app/src/main/assets/libPaypass.so`     | 135944  | `181ead2304e52b2001e9201576dcbcc2d62717f170cd774e0cf609620061077c` |
| `app/src/main/assets/libPaywave.so`     | 38064   | `877a0c1b79e10acfb042ca8094f3147aff4e8e68ccd85c33150f84726d3f7e4e` |
| `app/src/main/assets/libQPBOC.so`       | 33968   | `335d980d5b0ff98494fb037ae28a9ec2fc30719ac4dd8f8e28afe5f52d79fc0a` |
| `app/src/main/assets/libRuPay.so`       | 42160   | `cccf43225233af3cc25fa7ed44232dab00a0fc2d2badf81fc6f1a182c5f64d8d` |
| `app/src/main/assets/libWISE.so`        | 25812   | `7764b3caf6df4c1501b9c1deba70e8da075c6d43aa4b090ac219f9f819048556` |
| `emvlib/bypay.aar`                      | 265122  | `ac65f608d0dd6f1ebd81908c98d49659990a91d0a56247a266356b85eabd7b6e` |
| `gradle/wrapper/gradle-wrapper.jar`     | 59203   | `e996d452d2645e70c01c11143ca2d3742734a28da2bf61f25c82bdc288c9e637` |
