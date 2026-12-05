package com.company.pos.ui.payment

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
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
import com.company.pos.ui.payment.components.ResultActions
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
    private var newSales = 0
    private var otherWays = 0
    private var voids = 0
    private val languages = mutableListOf<AppLanguage>()

    private fun show(
        state: PaymentUiState,
        language: AppLanguage = AppLanguage.SPANISH_UY,
        showFaceFrame: Boolean = false,
        demo: Boolean = false,
        failureHoldMs: Long? = null,
    ) {
        compose.setContent {
            TerminalTestHost(language, feedback) {
                PaymentScreen(
                    state = state,
                    amount = amount,
                    options =
                        CheckoutOptions(
                            language,
                            showFaceFrame,
                            demo,
                            successHoldMs = 2_000,
                            failureHoldMs = failureHoldMs,
                        ),
                    actions =
                        ResultActions(
                            { retried++ },
                            { cancelled++ },
                            { newSales++ },
                            { otherWays++ },
                            { voids++ },
                        ),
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
    fun `a match shows the customer reference`() {
        show(state(Phase.Success("Martina", "1f9c2b7a")))

        compose.onNodeWithTag("result-success").assertExists()
        compose.onNodeWithText("Pagado").assertExists()
        compose.onNodeWithText("Hola, Martina · ref. 1f9c2b7a").assertExists()
        compose.waitForIdle()

        assertTrue(Cue.SUCCESS in feedback.played)
    }

    @Test
    fun `a match shows the name and reference in English`() {
        show(state(Phase.Success("Santiago", "1f9c2b7a")), language = AppLanguage.ENGLISH)

        compose.onNodeWithText("Hello, Santiago · ref. 1f9c2b7a").assertExists()
    }

    @Test
    fun `an anonymous match shows the reference only`() {
        show(state(Phase.Success(null, "1f9c2b7a")))

        compose.onNodeWithText("Ref. 1f9c2b7a").assertExists()
    }

    @Test
    fun `failure explains the reason and offers retry, cancel and another way to pay`() {
        show(state(Phase.Failure(FailureReason.NOT_FOUND)))

        compose.onNodeWithTag("result-failure").assertExists()
        compose.onNodeWithText("No te encontramos").assertExists()
        compose.onNodeWithTag("result-retry").performClick()
        compose.onNodeWithTag("result-cancel").performClick()
        compose.onNodeWithTag("result-pay-another-way").performClick()

        assertEquals(1, retried)
        assertEquals(1, cancelled)
        assertEquals(1, otherWays)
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

    @Test
    fun `waiting shows the large amount card, a face folds it into the capsule`() {
        show(state(Phase.WaitingForFace))

        compose.onNodeWithTag("amount-card").assertExists()
        compose.onNodeWithTag("amount-capsule").assertDoesNotExist()
    }

    @Test
    fun `waiting offers a small link to pay another way under the regular hint`() {
        show(state(Phase.WaitingForFace))

        compose.onNodeWithTag("status-panel").assertExists()
        compose.onNodeWithTag("checkout-pay-another-way").performClick()

        assertEquals(1, otherWays)
    }

    @Test
    fun `a captured face gets the screen, a one-line hint and no other-way link`() {
        show(state(Phase.Aligning(FaceHint.MOVE_CLOSER)))

        compose.onNodeWithTag("status-panel-compact").assertExists()
        compose.onNodeWithTag("status-panel").assertDoesNotExist()
        compose.onNodeWithTag("checkout-pay-another-way").assertDoesNotExist()
        compose.onNodeWithTag("checkout-cancel").assertExists()
    }

    @Test
    fun `while capturing the amount is a capsule with a live status`() {
        show(state(Phase.Processing))

        compose.onNodeWithTag("amount-capsule").assertExists()
        compose.onNodeWithText("TOTAL").assertExists()
    }

    @Test
    fun `an aligned face shows the capsule in Russian`() {
        show(state(Phase.Aligning(null)), language = AppLanguage.RUSSIAN)

        compose.onNodeWithText("ИТОГО").assertExists()
    }

    @Test
    fun `the cashier can start the next sale from the receipt`() {
        show(state(Phase.Success("Martina", "1f9c2b7a")))

        compose.onNodeWithTag("result-new-sale").performClick()

        assertEquals(1, newSales)
    }

    @Test
    fun `charging shows progress and offers no way out`() {
        show(state(Phase.Paying))

        compose.onNodeWithText("Procesando el pago…").assertExists()
        compose.onNodeWithTag("amount-capsule").assertExists()
        compose.onNodeWithTag("checkout-cancel").assertDoesNotExist()
        compose.onNodeWithTag("checkout-pay-another-way").assertDoesNotExist()
        compose.onNodeWithTag("result-success").assertDoesNotExist()
        compose.waitForIdle()

        assertTrue(feedback.played.isEmpty())
    }

    @Test
    fun `voiding shows progress and offers no way out`() {
        show(state(Phase.Voiding), language = AppLanguage.ENGLISH)

        compose.onNodeWithText("Voiding the payment…").assertExists()
        compose.onNodeWithTag("checkout-cancel").assertDoesNotExist()
        compose.onNodeWithTag("checkout-pay-another-way").assertDoesNotExist()
        compose.onNodeWithTag("result-voided").assertDoesNotExist()
    }

    @Test
    fun `an approved sale can be voided but not cancelled`() {
        show(state(Phase.Success("Martina", "9a8b7c6d")))

        compose.onNodeWithTag("checkout-cancel").assertDoesNotExist()
        compose.onNodeWithTag("result-void").performClick()
        compose.onNodeWithTag("result-new-sale").performClick()

        assertEquals(1, voids)
        assertEquals(1, newSales)
        assertEquals(0, cancelled)
    }

    @Test
    fun `a voided sale says so and offers another way to pay or cancel`() {
        show(state(Phase.Voided("9a8b7c6d")))

        compose.onNodeWithTag("result-voided").assertExists()
        compose.onNodeWithText("Pago anulado").assertExists()
        compose.onNodeWithText("El cobro fue anulado. Ref. 9a8b7c6d").assertExists()
        compose.onNodeWithTag("result-retry").assertDoesNotExist()
        compose.onNodeWithTag("result-pay-another-way").performClick()
        compose.onNodeWithTag("result-cancel").performClick()
        compose.waitForIdle()

        assertEquals(1, otherWays)
        assertEquals(1, cancelled)
        assertTrue(Cue.SUCCESS !in feedback.played && Cue.FAILURE !in feedback.played)
    }

    @Test
    fun `a demo terminal marks the receipt, a real one does not`() {
        show(state(Phase.Success("Martina", "1f9c2b7a")), demo = true)

        compose.onNodeWithTag("result-demo-marker").assertExists()
        compose.onNodeWithTag("result-receipt-time").assertExists()
    }

    @Test
    fun `a real terminal prints no demo marker on the receipt`() {
        show(state(Phase.Success("Martina", "1f9c2b7a")))

        compose.onNodeWithTag("result-demo-marker").assertDoesNotExist()
    }

    @Test
    fun `a failure with a hold counts down to a new payment`() {
        show(state(Phase.Failure(FailureReason.NOT_FOUND)), failureHoldMs = 6_000)

        compose.onNodeWithText("Nuevo pago").assertExists()
        compose.onNodeWithTag("result-cancel").performClick()

        assertEquals(1, cancelled)
    }

    @Test
    fun `a decline names the reason and allows a retry`() {
        show(state(Phase.Failure(FailureReason.PAYMENT_INSUFFICIENT_FUNDS)))

        compose.onNodeWithTag("result-failure").assertExists()
        compose.onNodeWithText("Fondos insuficientes").assertExists()
        compose.onNodeWithTag("result-retry").performClick()

        assertEquals(1, retried)
    }

    @Test
    fun `an unconfirmed sale asks for verification and offers no retry`() {
        show(state(Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED)))

        compose.onNodeWithText("Pago no confirmado").assertExists()
        compose.onNodeWithTag("result-retry").assertDoesNotExist()
        compose.onNodeWithTag("result-pay-another-way").assertExists()
        compose.onNodeWithTag("result-cancel").performClick()

        assertEquals(1, cancelled)
    }

    @Test
    fun `an unconfirmed void asks for verification and offers no retry`() {
        show(state(Phase.Failure(FailureReason.VOID_NOT_CONFIRMED)))

        compose.onNodeWithText("Anulación no confirmada").assertExists()
        compose.onNodeWithTag("result-retry").assertDoesNotExist()
        compose.onNodeWithTag("result-void").assertDoesNotExist()
    }

    @Test
    fun `a face lost for a moment keeps the scanner open`() {
        var phase by mutableStateOf<Phase>(Phase.Aligning(null))

        compose.setContent {
            TerminalTestHost(AppLanguage.SPANISH_UY, feedback) {
                PaymentScreen(
                    state = state(phase),
                    amount = amount,
                    options =
                        CheckoutOptions(
                            AppLanguage.SPANISH_UY,
                            showFaceFrame = false,
                            demo = false,
                            successHoldMs = 2_000,
                        ),
                    actions = ResultActions({}, {}, {}, {}, {}),
                    onLanguageSelected = {},
                    camera = {},
                )
            }
        }
        compose.onNodeWithTag("amount-capsule").assertExists()

        compose.mainClock.autoAdvance = false
        phase = Phase.WaitingForFace
        compose.mainClock.advanceTimeBy(ENGAGEMENT_RELEASE_MS / 2)

        compose.onNodeWithTag("amount-capsule").assertExists()

        compose.mainClock.advanceTimeBy(ENGAGEMENT_RELEASE_MS * 2)

        compose.onNodeWithTag("amount-card").assertExists()
    }
}
