import org.gradle.api.tasks.testing.logging.TestExceptionFormat
import org.gradle.api.tasks.testing.logging.TestLogEvent
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kover)
}

val repositoryRoot: Directory = rootProject.layout.projectDirectory.dir("..")

apply(from = "../gradle/models.gradle.kts")

androidComponents {
    onVariants { variant ->
        variant.sources.assets?.addGeneratedSourceDirectory(tasks.named("packageModels")) { task ->
            task.property("outputDir") as DirectoryProperty
        }
    }
}

// Terminal configuration comes from Gradle properties (`-PbackendUrl=...` or
// ~/.gradle/gradle.properties); the defaults point at a local gateway. No secrets here:
// terminal authentication is mTLS with a per-device key (ROADMAP S7). `certificatePins` is a
// comma-separated list of `sha256/<base64>` pins of the gateway certificate; a release build
// refuses to start without them. The timeouts are uncalibrated defaults until ROADMAP S8.
fun buildValue(
    name: String,
    default: String,
): String = "\"${(findProperty(name) ?: default)}\""

// The CA that signs the gateway certificate, as a PEM bundle (`-PgatewayCaFile=<path>`). It is
// public, not a secret. A debug build defaults to the stand's `out/pki/ca.crt` when that file
// exists (`cargo xtask pki`); a release build gets one only from the property. Blank means the
// system trust store.
fun gatewayCaPem(default: File?): String {
    val file = (findProperty("gatewayCaFile") as String?)?.let { file(it) } ?: default?.takeIf { it.isFile }
    val pem = file?.readText()?.trim().orEmpty()

    return "\"" +
        pem
            .replace("\\", "\\\\")
            .replace("\"", "\\\"")
            .replace("\r", "")
            .replace("\n", "\\n") + "\""
}

android {
    namespace = "com.company.pos"
    compileSdk = 37

    defaultConfig {
        applicationId = "com.company.pos"
        minSdk = 29
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        buildConfigField("String", "BACKEND_URL", buildValue("backendUrl", "https://10.0.2.2:8443/"))
        buildConfigField("String", "CERTIFICATE_PINS", buildValue("certificatePins", ""))
        buildConfigField("String", "GATEWAY_CA_PEM", gatewayCaPem(null))
        buildConfigField("long", "CONNECT_TIMEOUT_MS", "${findProperty("connectTimeoutMs") ?: "3000"}L")
        buildConfigField("long", "CALL_TIMEOUT_MS", "${findProperty("callTimeoutMs") ?: "8000"}L")
        buildConfigField("String", "STORE_NAME", buildValue("storeName", "FacePay Demo"))
        vectorDrawables {
            useSupportLibrary = true
        }
        // POS terminals are ARM; each extra ABI adds ~30 MB of ONNX Runtime to the APK.
        ndk {
            abiFilters += listOf("arm64-v8a", "armeabi-v7a")
        }
    }

    buildTypes {
        debug {
            buildConfigField("String", "GATEWAY_CA_PEM", gatewayCaPem(repositoryRoot.file("out/pki/ca.crt").asFile))

            // Emulators: x86_64 images and the 32-bit x86 images (API 29 and older).
            ndk {
                abiFilters += listOf("x86_64", "x86")
            }
        }

        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }

    lint {
        abortOnError = true
        checkDependencies = true
        htmlReport = true
        xmlReport = true
        htmlOutput = repositoryRoot.file("out/reports/android-lint/lint.html").asFile
        xmlOutput = repositoryRoot.file("out/reports/android-lint/lint.xml").asFile
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
        unitTests.isIncludeAndroidResources = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_21)
        allWarningsAsErrors.set(false)
        freeCompilerArgs.addAll(
            "-opt-in=kotlinx.coroutines.ExperimentalCoroutinesApi",
            "-opt-in=androidx.compose.material3.ExperimentalMaterial3Api",
        )
    }
}

// Every unit-test run leaves JUnit XML, an HTML report and the full console stream
// under out/, next to the Rust test results. The report locations are set after
// evaluation because AGP assigns its own defaults when it creates the test tasks.
afterEvaluate {
    tasks.withType<Test>().configureEach {
        reports.junitXml.outputLocation.set(repositoryRoot.dir("out/test-results/android/$name"))
        reports.html.outputLocation.set(repositoryRoot.dir("out/reports/android-tests/$name"))
    }
}

tasks.withType<Test>().configureEach {
    environment("FACEPAY_OUT_DIR", repositoryRoot.dir("out").asFile.absolutePath)
    testLogging {
        events(
            TestLogEvent.STARTED,
            TestLogEvent.PASSED,
            TestLogEvent.SKIPPED,
            TestLogEvent.FAILED,
            TestLogEvent.STANDARD_OUT,
            TestLogEvent.STANDARD_ERROR,
        )
        exceptionFormat = TestExceptionFormat.FULL
        showStandardStreams = true
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.activity.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons.extended)
    implementation(libs.androidx.camera.core)
    implementation(libs.androidx.camera.camera2)
    implementation(libs.androidx.camera.lifecycle)
    implementation(libs.androidx.camera.view)
    implementation(libs.retrofit)
    implementation(libs.retrofit.converter.gson)
    implementation(libs.okhttp)
    implementation(libs.onnxruntime.android)
    implementation(libs.timber)
    debugImplementation(libs.androidx.compose.ui.tooling)
    testImplementation(libs.junit4)
    testImplementation(libs.mockk)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.robolectric)
    testImplementation(libs.androidx.test.core)
    testImplementation(libs.androidx.test.junit)
    testImplementation(libs.turbine)
    testImplementation(libs.okhttp.mockwebserver)
    testImplementation(libs.okhttp.tls)
    testImplementation(platform(libs.androidx.compose.bom))
    testImplementation(libs.androidx.compose.ui.test.junit4)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
}

// Coverage of the JVM unit tests (Robolectric included). Classes that only run on a real
// terminal — camera binding, ONNX inference, YUV conversion, the activity shell, SoundPool —
// are excluded explicitly; everything else is held to the bounds below.
kover {
    reports {
        filters {
            excludes {
                classes(
                    "com.company.pos.ai.*",
                    "com.company.pos.utils.ImageUtils*",
                    "com.company.pos.ui.components.CameraPreview*",
                    "com.company.pos.data.device.CameraBindingLogger*",
                    "com.company.pos.MainActivity*",
                    "com.company.pos.PosApplication*",
                    "com.company.pos.dev.*",
                    "com.company.pos.ui.terminal.TerminalRouteKt*",
                    "com.company.pos.ui.feedback.SoundPoolFeedbackPlayer*",
                    "com.company.pos.BuildConfig",
                    "*ComposableSingletons*",
                )
            }
        }
        variant("debug") {
            xml { xmlFile.set(repositoryRoot.file("out/reports/coverage/android/kover.xml")) }
            html { htmlDir.set(repositoryRoot.dir("out/reports/coverage/android/html")) }
            verify {
                rule("line coverage") {
                    bound { minValue.set(95) }
                }
            }
        }
    }
}
