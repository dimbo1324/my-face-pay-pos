package com.company.pos.ui

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.domain.AmountInput
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.domain.RefusalReason
import com.company.pos.domain.TerminalSettings
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import com.company.pos.ui.entry.AmountEntryScreen
import com.company.pos.ui.payment.CheckoutOptions
import com.company.pos.ui.payment.FaceBox
import com.company.pos.ui.payment.FaceHint
import com.company.pos.ui.payment.FaceTracking
import com.company.pos.ui.payment.FailureReason
import com.company.pos.ui.payment.FrameSpec
import com.company.pos.ui.payment.PaymentScreen
import com.company.pos.ui.payment.PaymentUiState
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.payment.components.ResultActions
import com.company.pos.ui.payment.toView
import com.company.pos.ui.practice.PracticeCheck
import com.company.pos.ui.practice.PracticeFace
import com.company.pos.ui.practice.PracticeScreen
import com.company.pos.ui.practice.PracticeSmile
import com.company.pos.ui.practice.PracticeUiState
import com.company.pos.ui.terminal.PermissionScreen
import com.company.pos.ui.terminal.TerminalUiState
import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Renders every screen with real drawing (Robolectric native graphics) and writes PNGs to
 * `out/screenshots/android/`, so the design can be reviewed without a device. Each image
 * is also checked not to be blank.
 */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class ScreenshotTest {
    @get:Rule
    val compose = createComposeRule()

    private class Screen(
        val name: String,
        val content: @Composable () -> Unit,
    )

    private val amount = Money(125_050, Currency.UYU)
    private val screen = mutableStateOf<Screen?>(null)
    private var started = false

    private fun snapshot(
        name: String,
        language: AppLanguage = AppLanguage.SPANISH_UY,
        content: @Composable () -> Unit,
    ) {
        screen.value = Screen(name) { TerminalTestHost(language) { content() } }

        if (!started) {
            compose.setContent { screen.value?.let { current -> key(current.name) { current.content() } } }
            started = true
        }

        compose.mainClock.advanceTimeBy(3_000)

        val bitmap = compose.onRoot().captureToImage().asAndroidBitmap()
        val directory = File(System.getenv("FACEPAY_OUT_DIR") ?: "../../out", "screenshots/android").apply { mkdirs() }

        File(directory, "$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }

        val distinct =
            (0 until bitmap.width step 24)
                .flatMap { x ->
                    (0 until bitmap.height step 24).map { y ->
                        bitmap.getPixel(
                            x,
                            y,
                        )
                    }
                }.toSet()

        assertTrue("$name looks blank", distinct.size > 8)
    }

    private fun entry(
        minor: Long,
        language: AppLanguage,
        currency: Currency = Currency.UYU,
    ) = snapshot("entry-${language.shortCode.lowercase()}-${currency.code.lowercase()}-$minor", language) {
        AmountEntryScreen(
            TerminalUiState(
                TerminalSettings(language = language, currency = currency),
                AmountInput(minor),
            ),
            {},
            {},
            {},
            {},
        )
    }

    private fun checkout(
        name: String,
        phase: Phase,
        language: AppLanguage = AppLanguage.SPANISH_UY,
        face: FaceTracking? = null,
    ) = snapshot("checkout-$name", language) {
        PaymentScreen(
            state = PaymentUiState(amount, phase, face),
            amount = amount,
            options = CheckoutOptions(language, showFaceFrame = face != null, demo = true, successHoldMs = 4_500),
            actions = ResultActions({}, {}, {}, {}, {}),
            onLanguageSelected = {},
            camera = { FakeCameraFeed(face) },
        )
    }

    @Test
    fun `amount entry in every language and currency`() {
        entry(0, AppLanguage.SPANISH_UY)
        entry(125_050, AppLanguage.SPANISH_UY)
        entry(4_999, AppLanguage.ENGLISH, Currency.USD)
        entry(9_990_000, AppLanguage.RUSSIAN)
    }

    @Test
    fun `checkout guidance phases`() {
        checkout("waiting", Phase.WaitingForFace)
        checkout("hint-closer", Phase.Aligning(FaceHint.MOVE_CLOSER), AppLanguage.ENGLISH)
        checkout(
            "aligned",
            Phase.Aligning(null),
            face = FaceTracking(FaceBox(120f, 150f, 360f, 470f), FrameSpec(480, 640, mirrored = true)),
        )
        checkout("processing", Phase.Processing, AppLanguage.RUSSIAN)
    }

    @Test
    fun `the oval follows a near, a far and an off-centre head`() {
        val frame = FrameSpec(480, 640, mirrored = true)

        checkout("follow-near", Phase.Aligning(null), face = FaceTracking(FaceBox(80f, 150f, 400f, 540f), frame))
        checkout(
            "follow-far",
            Phase.Aligning(FaceHint.MOVE_CLOSER),
            face = FaceTracking(FaceBox(195f, 260f, 285f, 370f), frame),
        )
        checkout(
            "follow-side",
            Phase.Aligning(FaceHint.CENTER_FACE),
            face = FaceTracking(FaceBox(20f, 220f, 200f, 440f), frame),
        )
    }

    @Test
    fun `checkout results`() {
        checkout("success", Phase.Success("Martina", "1f9c2b7a"))
        checkout("failure-not-found", Phase.Failure(FailureReason.NOT_FOUND))
        checkout("failure-unavailable", Phase.Failure(FailureReason.UNAVAILABLE), AppLanguage.ENGLISH)
    }

    @Test
    fun `practice mode`() {
        val face = FaceTracking(FaceBox(120f, 150f, 360f, 470f), FrameSpec(480, 640, mirrored = true))

        snapshot("practice-smile-confirmed", AppLanguage.RUSSIAN) {
            PracticeScreen(
                state =
                    PracticeUiState(
                        face = face,
                        who = PracticeFace.ONE,
                        smile = SmileMeter.CONFIRMED,
                        smileStatus = PracticeSmile.CONFIRMED,
                        check = PracticeCheck.Refused(RefusalReason.LIVENESS),
                        framesPerSecond = 3.7f,
                    ),
                onServerCheck = {},
                onClose = {},
                camera = { FakeCameraFeed(face) },
            )
        }
    }

    @Test
    fun `camera permission`() {
        snapshot("permission") { PermissionScreen(onRequest = {}) }
    }
}

/**
 * Stands in for the camera preview: a soft warm gradient like an indoor scene, and a light head
 * where [face] is, placed as the real preview would show it.
 */
@Composable
private fun FakeCameraFeed(face: FaceTracking? = null) {
    Canvas(
        Modifier
            .fillMaxSize()
            .background(Brush.verticalGradient(listOf(Color(0xFF6B5B53), Color(0xFF3A3431), Color(0xFF1E1B1A)))),
    ) {
        face?.let {
            val box = it.box.toView(it.frame, size)

            drawOval(Color(0xFFC9A48E), box.topLeft, box.size)
        }
    }
}
