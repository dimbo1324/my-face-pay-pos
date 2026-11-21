package com.company.pos.ui.payment

import com.company.pos.R
import com.company.pos.domain.CustomerReference
import com.company.pos.domain.DeclineReason
import com.company.pos.domain.PaymentId
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.VoidOutcome
import com.company.pos.testing.RecordingPayments
import com.company.pos.testing.RecordingRepository
import com.company.pos.ui.feedback.PhaseCues
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.payment.components.FailureTexts
import com.company.pos.ui.payment.components.ScanGeometry
import com.company.pos.ui.payment.components.ScanStatus
import com.company.pos.ui.theme.NightPosColors
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SaleResultMappingTest {
    private val paymentId = requireNotNull(PaymentId.parseOrNull(RecordingPayments.PAYMENT_ID))
    private val named = CustomerReference(RecordingRepository.USER_ID, "Martina")
    private val anonymous = CustomerReference(RecordingRepository.USER_ID, null)

    @Test
    fun `an approved sale shows the customer name and the short payment reference`() {
        assertEquals(
            Phase.Success("Martina", "9a8b7c6d"),
            PaymentOutcome.toPhase(SaleOutcome.Approved(paymentId), named.displayName),
        )
        assertEquals(
            Phase.Success(null, "9a8b7c6d"),
            PaymentOutcome.toPhase(SaleOutcome.Approved(paymentId), anonymous.displayName),
        )
    }

    @Test
    fun `every decline reason maps to its own failure`() {
        mapOf(
            DeclineReason.INSUFFICIENT_FUNDS to FailureReason.PAYMENT_INSUFFICIENT_FUNDS,
            DeclineReason.NOT_PERMITTED to FailureReason.PAYMENT_NOT_PERMITTED,
            DeclineReason.LIMIT_EXCEEDED to FailureReason.PAYMENT_LIMIT_EXCEEDED,
            DeclineReason.PROCESSOR_UNAVAILABLE to FailureReason.PAYMENT_PROCESSOR_UNAVAILABLE,
            DeclineReason.DECISION_INVALID to FailureReason.PAYMENT_DECLINED,
            DeclineReason.UNSPECIFIED to FailureReason.PAYMENT_DECLINED,
        ).forEach { (decline, failure) ->
            assertEquals(
                Phase.Failure(failure),
                PaymentOutcome.toPhase(SaleOutcome.Declined(decline), named.displayName),
            )
        }
    }

    @Test
    fun `an unconfirmed sale is a failure that needs verification`() {
        assertEquals(
            Phase.Failure(FailureReason.PAYMENT_NOT_CONFIRMED),
            PaymentOutcome.toPhase(SaleOutcome.NotConfirmed, named.displayName),
        )
    }

    @Test
    fun `a void maps to voided or to an unconfirmed failure`() {
        assertEquals(Phase.Voided("9a8b7c6d"), PaymentOutcome.toPhase(VoidOutcome.Voided, paymentId))
        assertEquals(
            Phase.Failure(FailureReason.VOID_NOT_CONFIRMED),
            PaymentOutcome.toPhase(VoidOutcome.NotConfirmed, paymentId),
        )
    }

    @Test
    fun `only the two unconfirmed reasons need the cashier to verify`() {
        val verifying = FailureReason.entries.filter { it.needsVerification }

        assertEquals(listOf(FailureReason.PAYMENT_NOT_CONFIRMED, FailureReason.VOID_NOT_CONFIRMED), verifying)
        assertFalse(FailureReason.PAYMENT_DECLINED.needsVerification)
        assertFalse(FailureReason.UNAVAILABLE.needsVerification)
    }
}

class PaymentPhasePresentationTest {
    @Test
    fun `payment failures have their own texts`() {
        assertEquals(R.string.pay_limit_exceeded_title, FailureTexts.title(FailureReason.PAYMENT_LIMIT_EXCEEDED))
        assertEquals(R.string.pay_not_confirmed_subtitle, FailureTexts.subtitle(FailureReason.PAYMENT_NOT_CONFIRMED))
        assertEquals(R.string.void_not_confirmed_title, FailureTexts.title(FailureReason.VOID_NOT_CONFIRMED))
        assertEquals(R.string.pay_declined_subtitle, FailureTexts.subtitle(FailureReason.PAYMENT_DECLINED))
    }

    @Test
    fun `paying and voiding show their own status`() {
        assertEquals(R.string.phase_paying_title, ScanStatus.of(Phase.Paying).title)
        assertEquals(R.string.phase_paying_subtitle, ScanStatus.of(Phase.Paying).subtitle)
        assertEquals(ScanStatus.Tone.ACTIVE, ScanStatus.of(Phase.Paying).tone)
        assertEquals(R.string.phase_voiding_title, ScanStatus.of(Phase.Voiding).title)
        assertEquals(R.string.phase_voiding_subtitle, ScanStatus.of(Phase.Voiding).subtitle)
        assertEquals(ScanStatus.Tone.ACTIVE, ScanStatus.of(Phase.Voiding).tone)
    }

    @Test
    fun `resuming shows its own status, a full accent ring and no cue`() {
        assertEquals(R.string.phase_resuming_title, ScanStatus.of(Phase.Resuming).title)
        assertEquals(R.string.phase_resuming_subtitle, ScanStatus.of(Phase.Resuming).subtitle)
        assertEquals(ScanStatus.Tone.ACTIVE, ScanStatus.of(Phase.Resuming).tone)
        assertEquals(1f, ScanGeometry.progress(Phase.Resuming))
        assertEquals(NightPosColors.accent, ScanGeometry.ringColor(Phase.Resuming, NightPosColors))
        assertNull(PhaseCues.cueFor(null, Phase.Resuming))
    }

    @Test
    fun `the scan ring is full and coloured for the payment phases`() {
        val c = NightPosColors

        listOf(Phase.Paying, Phase.Voiding, Phase.Voided("ref")).forEach { phase ->
            assertEquals(1f, ScanGeometry.progress(phase))
        }
        assertEquals(c.accent, ScanGeometry.ringColor(Phase.Paying, c))
        assertEquals(c.accent, ScanGeometry.ringColor(Phase.Voiding, c))
        assertEquals(c.success, ScanGeometry.ringColor(Phase.Voided("ref"), c))
    }

    @Test
    fun `charging and voiding play no cue`() {
        assertNull(PhaseCues.cueFor(Phase.Processing, Phase.Paying))
        assertNull(PhaseCues.cueFor(Phase.Success(null, "ref"), Phase.Voiding))
        assertNull(PhaseCues.cueFor(Phase.Voiding, Phase.Voided("ref")))
        assertTrue(PhaseCues.cueFor(Phase.Paying, Phase.Failure(FailureReason.PAYMENT_DECLINED)) != null)
    }
}
