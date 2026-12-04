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
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.payment.components.FailureHold
import com.company.pos.ui.payment.components.ReceiptTime
import com.company.pos.ui.payment.components.ResultActions
import com.company.pos.ui.payment.components.ResultScreen
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.ZonedDateTime
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

class ReceiptTimeTest {
    private fun at(offset: ZoneOffset) = ZonedDateTime.of(LocalDateTime.of(2026, 12, 4, 14, 3, 27), offset)

    @Test
    fun `the time carries seconds and a negative zone offset`() {
        assertEquals("2026-12-04 14:03:27 UTC-03:00", ReceiptTime.format(at(ZoneOffset.ofHours(-3))))
    }

    @Test
    fun `a positive offset with minutes is shown in full`() {
        val moment = at(ZoneOffset.ofHoursMinutes(5, 30))

        assertEquals("2026-12-04 14:03:27 UTC+05:30", ReceiptTime.format(moment))
    }

    @Test
    fun `a zero offset is called UTC`() {
        assertEquals("2026-12-04 14:03:27 UTC", ReceiptTime.format(at(ZoneOffset.UTC)))
    }

    @Test
    fun `the zone of the device is used as given`() {
        val moment = ZonedDateTime.of(LocalDateTime.of(2026, 7, 1, 9, 5, 0), ZoneId.of("America/Montevideo"))

        assertEquals("2026-07-01 09:05:00 UTC-03:00", ReceiptTime.format(moment))
    }
}

class FailureHoldTest {
    @Test
    fun `a failure closes by itself only when a hold is set`() {
        assertEquals(5_000L, FailureHold.countdownMs(FailureReason.NOT_FOUND, 5_000))
        assertNull(FailureHold.countdownMs(FailureReason.NOT_FOUND, null))
    }

    @Test
    fun `a reason that needs verification never closes by itself`() {
        assertNull(FailureHold.countdownMs(FailureReason.PAYMENT_NOT_CONFIRMED, 5_000))
        assertNull(FailureHold.countdownMs(FailureReason.VOID_NOT_CONFIRMED, 5_000))
    }
}

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class ResultScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private var newPayments = 0
    private val moment = ZonedDateTime.of(LocalDateTime.of(2026, 12, 4, 14, 3, 27), ZoneOffset.ofHours(-3))

    private fun show(
        phase: Phase,
        language: AppLanguage = AppLanguage.ENGLISH,
        demo: Boolean = false,
        failureHoldMs: Long? = null,
    ) {
        compose.setContent {
            TerminalTestHost(language, RecordingFeedbackPlayer()) {
                ResultScreen(
                    phase = phase,
                    amount = Money(125_050, Currency.UYU),
                    language = language,
                    successHoldMs = 2_000,
                    actions = ResultActions({}, { newPayments++ }, {}, {}, {}),
                    failureHoldMs = failureHoldMs,
                    demo = demo,
                    nowProvider = { moment },
                )
            }
        }
    }

    @Test
    fun `success says paid and shows the receipt time with seconds and zone`() {
        show(Phase.Success("Martina", "1f9c2b7a"))

        compose.onNodeWithText("Paid").assertExists()
        compose.onNodeWithText("2026-12-04 14:03:27 UTC-03:00").assertExists()
        compose.onNodeWithText("New payment").assertExists()
        compose.onNodeWithTag("result-demo-marker").assertDoesNotExist()
    }

    @Test
    fun `success titles per language`() {
        show(Phase.Success(null, "1f9c2b7a"), language = AppLanguage.RUSSIAN)

        compose.onNodeWithText("Оплачено").assertExists()
        compose.onNodeWithText("Новая оплата").assertExists()
    }

    @Test
    fun `the demo marker is shown only in a demo`() {
        show(Phase.Success(null, "1f9c2b7a"), demo = true)

        compose.onNodeWithTag("result-demo-marker").assertExists()
    }

    @Test
    fun `a failure offers a new payment that goes back to amount entry`() {
        show(Phase.Failure(FailureReason.NOT_FOUND), failureHoldMs = 5_000)

        compose.onNodeWithText("New payment").assertExists()
        compose.onNodeWithTag("result-retry").assertExists()
        compose.onNodeWithTag("result-cancel").performClick()

        assertEquals(1, newPayments)
    }

    @Test
    fun `an unconfirmed payment still shows a plain new payment button`() {
        show(Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED), failureHoldMs = 5_000)

        compose.onNodeWithTag("result-retry").assertDoesNotExist()
        compose.onNodeWithTag("result-cancel").performClick()

        assertEquals(1, newPayments)
    }
}
