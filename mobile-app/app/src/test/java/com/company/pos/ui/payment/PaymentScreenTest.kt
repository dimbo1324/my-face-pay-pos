package com.company.pos.ui.payment

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.testing.RecordingFeedbackPlayer
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import com.company.pos.ui.feedback.Cue
import com.company.pos.ui.payment.PaymentUiState.Phase
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class PaymentScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val amount = Money(125_050, Currency.UYU)
    private val feedback = RecordingFeedbackPlayer()
    private var cancelled = 0
    private var retried = 0
    private val languages = mutableListOf<AppLanguage>()

    private fun show(
        state: PaymentUiState,
        language: AppLanguage = AppLanguage.SPANISH_UY,
        showFaceFrame: Boolean = false,
        demo: Boolean = false,
    ) {
        compose.setContent {
            TerminalTestHost(language, feedback) {
                PaymentScreen(
                    state = state,
                    amount = amount,
                    options = CheckoutOptions(language, showFaceFrame, demo, successHoldMs = 2_000),
                    onCancel = { cancelled++ },
                    onRetry = { retried++ },
                    onLanguageSelected = { languages += it },
                    camera = {},
                )
            }
        }
    }

    private fun state(phase: Phase) = PaymentUiState(amount = amount, phase = phase)

    @Test
    fun `waiting asks the customer to look at the camera`() {
        show(state(Phase.WaitingForFace))

        compose.onNodeWithText("Mirá a la cámara").assertExists()
        compose.onNodeWithText("TOTAL A PAGAR").assertExists()
        compose.onNodeWithTag("scan-overlay").assertExists()
    }

    @Test
    fun `alignment hints guide the customer`() {
        show(state(Phase.Aligning(FaceHint.MOVE_CLOSER)), language = AppLanguage.ENGLISH)

        compose.onNodeWithText("Move a little closer").assertExists()
        compose.onNodeWithText("Keep your face inside the oval").assertExists()
    }

    @Test
    fun `a locked face chimes and says hold still`() {
        show(state(Phase.Aligning(null)))

        compose.onNodeWithText("¡Perfecto! Quedate quieto").assertExists()
        compose.waitForIdle()

        assertEquals(listOf(Cue.FACE_LOCKED), feedback.played)
    }

    @Test
    fun `verification shows progress`() {
        show(state(Phase.Processing), language = AppLanguage.RUSSIAN)

        compose.onNodeWithText("Проверяем…").assertExists()
        compose.waitForIdle()

        assertEquals(listOf(Cue.SCAN_START), feedback.played)
    }

    @Test
    fun `success shows the receipt with the customer`() {
        show(state(Phase.Success("Martina", "•• 4821")))

        compose.onNodeWithTag("result-success").assertExists()
        compose.onNodeWithText("Pago aprobado").assertExists()
        compose.onNodeWithText("Gracias, Martina · tarjeta •• 4821").assertExists()
        compose.waitForIdle()

        assertTrue(Cue.SUCCESS in feedback.played)
    }

    @Test
    fun `success without card or name thanks the customer`() {
        show(state(Phase.Success("Santiago", null)), language = AppLanguage.ENGLISH)

        compose.onNodeWithText("Thank you, Santiago").assertExists()
    }

    @Test
    fun `anonymous success uses the plain thanks`() {
        show(state(Phase.Success(null, null)))

        compose.onNodeWithText("Gracias por tu compra").assertExists()
    }

    @Test
    fun `failure explains the reason and offers retry and cancel`() {
        show(state(Phase.Failure(FailureReason.INSUFFICIENT_FUNDS)))

        compose.onNodeWithTag("result-failure").assertExists()
        compose.onNodeWithText("Fondos insuficientes").assertExists()
        compose.onNodeWithTag("result-retry").performClick()
        compose.onNodeWithTag("result-cancel").performClick()

        assertEquals(1, retried)
        assertEquals(1, cancelled)
        assertTrue(Cue.FAILURE in feedback.played)
    }

    @Test
    fun `the cashier can cancel and the customer can switch language`() {
        show(state(Phase.WaitingForFace))

        compose.onNodeWithTag("checkout-cancel").performClick()
        compose.onNodeWithText("RU").performClick()

        assertEquals(1, cancelled)
        assertEquals(listOf(AppLanguage.RUSSIAN), languages)
    }

    @Test
    fun `diagnostic frame and demo badge appear when enabled`() {
        val face = FaceTracking(FaceBox(100f, 100f, 300f, 300f), FrameSpec(640, 480, mirrored = true))

        show(PaymentUiState(amount, Phase.Aligning(null), face), showFaceFrame = true, demo = true)

        compose.onNodeWithTag("debug-face-box").assertExists()
        compose.onNodeWithTag("demo-badge").assertExists()
    }
}
