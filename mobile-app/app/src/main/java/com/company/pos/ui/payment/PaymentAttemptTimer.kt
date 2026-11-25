package com.company.pos.ui.payment

import com.company.pos.domain.MonotonicClock
import com.company.pos.logging.LogTags
import timber.log.Timber

/**
 * Times one checkout attempt on the monotonic clock and writes exactly one `PaymentTiming` line
 * when it ends — the measurement "from the smile to the answer" is read from those lines. Each
 * step is also logged as it is reached, under the same `sale` id, so a run can be followed.
 *
 * The line format is a contract with the log parser and must not change:
 * `payment timing: sale=<id> outcome=<OUTCOME> smile_to_answer_ms=<n> frame_to_answer_ms=<n>
 * identify_ms=<n> pay_ms=<n>`, with `-1` for a duration that does not apply. Only ids, outcome
 * names and durations are written; nothing about the customer or the amount.
 *
 * Not thread-safe: the checkout calls it from the main thread only.
 */
class PaymentAttemptTimer(
    private val clock: MonotonicClock,
) {
    private var sale: String? = null
    private var startedAt = NONE
    private var bestShotAt = NONE
    private var identifiedAt = NONE
    private var smileAt = NONE
    private var paymentSentAt = NONE
    private var paymentAnsweredAt = NONE

    /** True between [start] and [finish]. */
    val running: Boolean
        get() = sale != null

    /** Starts timing the attempt [sale]; an attempt still running is finished as [ABANDONED]. */
    fun start(sale: String) {
        if (running) {
            finish(ABANDONED)
        }

        this.sale = sale
        startedAt = clock.elapsedMillis()
        bestShotAt = NONE
        identifiedAt = NONE
        smileAt = NONE
        paymentSentAt = NONE
        paymentAnsweredAt = NONE
    }

    fun bestShotSent() {
        bestShotAt = mark(Step.BEST_SHOT_SENT)
    }

    fun identified() {
        identifiedAt = mark(Step.IDENTIFIED)
    }

    fun smileConfirmed() {
        smileAt = mark(Step.SMILE_CONFIRMED)
    }

    fun paymentSent() {
        paymentSentAt = mark(Step.PAYMENT_SENT)
    }

    fun paymentAnswered() {
        paymentAnsweredAt = mark(Step.ANSWER_RECEIVED)
    }

    /** Writes the timing line of the running attempt with its final [outcome]; a no-op otherwise. */
    fun finish(outcome: String) {
        val id = sale ?: return
        val answeredAt = clock.elapsedMillis()
        val line =
            "payment timing: sale=$id outcome=$outcome" +
                " smile_to_answer_ms=${span(smileAt, answeredAt)}" +
                " frame_to_answer_ms=${span(bestShotAt, answeredAt)}" +
                " identify_ms=${span(bestShotAt, identifiedAt)}" +
                " pay_ms=${span(paymentSentAt, paymentAnsweredAt)}"

        sale = null
        Timber.tag(TAG).i(line)
    }

    private fun mark(step: Step): Long {
        val id = sale ?: return NONE
        val now = clock.elapsedMillis()

        Timber.i("payment step: sale=%s step=%s since_start_ms=%d", id, step.label, now - startedAt)

        return now
    }

    private fun span(
        from: Long,
        to: Long,
    ): Long = if (from == NONE || to == NONE) NONE else (to - from).coerceAtLeast(0)

    private enum class Step(
        val label: String,
    ) {
        BEST_SHOT_SENT("best_shot_sent"),
        IDENTIFIED("identified"),
        SMILE_CONFIRMED("smile_confirmed"),
        PAYMENT_SENT("payment_sent"),
        ANSWER_RECEIVED("answer_received"),
    }

    companion object {
        /** The Timber tag of the timing line; the log parser selects lines by it. */
        const val TAG = LogTags.PAYMENT_TIMING

        /** The attempt ended without a result: a new attempt started or the screen went away. */
        const val ABANDONED = "ABANDONED"

        /** The cashier or the customer cancelled before a result. */
        const val CANCELLED = "CANCELLED"

        /** The customer chose card, phone or QR before a result. */
        const val PAY_ANOTHER_WAY = "PAY_ANOTHER_WAY"

        /** The payment was approved by the gateway. */
        const val APPROVED = "APPROVED"

        /** The approved payment was voided by the cashier. */
        const val VOIDED = "VOIDED"

        /** The outcome name of a final [phase]: `APPROVED`, `VOIDED`, or the failure reason's name. */
        fun outcomeOf(phase: PaymentUiState.Phase): String? =
            when (phase) {
                is PaymentUiState.Phase.Success -> APPROVED
                is PaymentUiState.Phase.Voided -> VOIDED
                is PaymentUiState.Phase.Failure -> phase.reason.name
                else -> null
            }

        private const val NONE = -1L
    }
}
