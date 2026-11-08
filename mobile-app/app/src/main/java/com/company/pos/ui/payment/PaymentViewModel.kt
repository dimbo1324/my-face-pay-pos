package com.company.pos.ui.payment

import androidx.camera.core.ImageProxy
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.ai.PipelineResult
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.data.repository.PaymentRepository
import com.company.pos.domain.CustomerReference
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentId
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.VoidOutcome
import com.company.pos.ui.payment.PaymentUiState.Phase
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import timber.log.Timber

/**
 * How long results stay on screen before the terminal moves on by itself. An approved sale
 * stays for [successHoldMs], which is also how long the cashier can still void it; a result
 * that needs the cashier's verification never closes by itself.
 */
data class PaymentTiming(
    val successHoldMs: Long = 15_000L,
    val failureTimeoutMs: Long = 20_000L,
)

/**
 * One face checkout: frames → alignment hints → best shot → server decision → charge → result.
 * The sale is sent exactly once per matched identification. The screen is closed through
 * [events]; the terminal decides what comes next.
 */
class PaymentViewModel(
    private val processor: FaceFrameProcessor,
    private val identifications: IdentificationRepository,
    private val payments: PaymentRepository,
    private val timing: PaymentTiming = PaymentTiming(),
    private val newTransactionId: () -> String = { UUID.randomUUID().toString() },
) : ViewModel() {
    private val mutableState = MutableStateFlow(PaymentUiState())
    private val mutableEvents = MutableSharedFlow<PaymentEvent>(extraBufferCapacity = 1)
    private val hintStabilizer = HintStabilizer()
    private val inFlight = AtomicBoolean(false)
    private var transactionId: String = newTransactionId()
    private var mirrored = true
    private var timeoutJob: Job? = null
    private var saleRequestId: String? = null
    private var approvedPayment: PaymentId? = null
    private var voidRequestId: String? = null

    @Volatile
    private var active = false

    val state: StateFlow<PaymentUiState> = mutableState.asStateFlow()

    val events: SharedFlow<PaymentEvent> = mutableEvents.asSharedFlow()

    fun begin(
        amount: Money,
        mirrored: Boolean,
    ) {
        this.mirrored = mirrored

        if (active) {
            Timber.i("checkout already running, begin ignored: request=%s", transactionId)

            return
        }

        startAttempt(amount)
    }

    fun retry() {
        val amount = mutableState.value.amount ?: return
        val phase = mutableState.value.phase

        if (phase.holdsCharge || (phase is Phase.Failure && phase.reason.needsVerification)) {
            Timber.w("checkout retry refused, the charge needs the cashier: request=%s", transactionId)

            return
        }

        Timber.i("checkout retry: request=%s", transactionId)
        startAttempt(amount)
    }

    fun cancel() {
        if (isChargeLocked("cancel")) {
            return
        }

        Timber.i("checkout cancelled: request=%s phase=%s", transactionId, mutableState.value.phase)
        close(PaymentEvent.Closed(paid = false))
    }

    /** The customer or cashier chooses card, phone or QR instead of the face. */
    fun payAnotherWay() {
        if (isChargeLocked("pay another way")) {
            return
        }

        Timber.i("pay another way requested: request=%s phase=%s", transactionId, mutableState.value.phase)
        close(PaymentEvent.ClassicPaymentRequested)
    }

    /** Skips the success countdown: the cashier starts the next sale right away. */
    fun completeSale() {
        if (active && mutableState.value.phase is Phase.Success) {
            Timber.i("next sale requested: request=%s", transactionId)
            close(PaymentEvent.Closed(paid = true))
        }
    }

    /**
     * Cancels an approved sale. Sent at most once per sale, and only while the approval is on
     * screen; the outcome is shown either way and an unconfirmed void is never taken for success.
     */
    fun voidPayment() {
        val payment = approvedPayment

        if (!active || payment == null || mutableState.value.phase !is Phase.Success || voidRequestId != null) {
            return
        }

        val requestId = newTransactionId()

        voidRequestId = requestId
        timeoutJob?.cancel()
        mutableState.update { it.copy(phase = Phase.Voiding) }
        Timber.i("void requested: request=%s payment_request=%s", requestId, saleRequestId)

        viewModelScope.launch {
            val outcome =
                try {
                    payments.cancel(payment, requestId)
                } catch (error: CancellationException) {
                    throw error
                } catch (error: RuntimeException) {
                    Timber.e(error, "void failed unexpectedly: request=%s", requestId)
                    VoidOutcome.NotConfirmed
                }

            showResult(PaymentOutcome.toPhase(outcome, payment))
        }
    }

    /** CameraX entry point. Every frame is closed exactly once, whatever happens. */
    fun onFrame(image: ImageProxy) {
        if (!active || !mutableState.value.phase.acceptsFrames ||
            !inFlight.compareAndSet(false, true)
        ) {
            image.close()

            return
        }

        viewModelScope.launch {
            try {
                handle(processor.processFrame(image))
            } catch (error: CancellationException) {
                throw error
            } catch (error: RuntimeException) {
                Timber.e(error, "frame processing failed: request=%s", transactionId)
                showResult(Phase.Failure(FailureReason.UNKNOWN))
            } finally {
                inFlight.set(false)
                image.close()
            }
        }
    }

    private suspend fun handle(result: PipelineResult) {
        if (!active || !mutableState.value.phase.acceptsFrames) {
            return
        }

        when (result) {
            PipelineResult.NoFaceDetected -> {
                hintStabilizer.reset()
                mutableState.update { it.copy(phase = Phase.WaitingForFace, face = null) }
            }

            is PipelineResult.FaceDetected -> {
                val frame = FrameSpec(result.frameWidth, result.frameHeight, mirrored)
                val rect = result.boundingBox.rect
                val box = FaceBox(rect.left, rect.top, rect.right, rect.bottom)
                val hint = hintStabilizer.submit(FaceHintResolver.resolve(box, frame))

                mutableState.update { it.copy(phase = Phase.Aligning(hint), face = FaceTracking(box, frame)) }
            }

            is PipelineResult.Completed -> {
                identify(result.capture)
            }
        }
    }

    private suspend fun identify(capture: FaceCapture) {
        hintStabilizer.reset()
        mutableState.update { it.copy(phase = Phase.Processing, face = null) }
        Timber.i("best shot accepted, identifying: request=%s", transactionId)

        val outcome = identifications.identify(capture, transactionId)

        if (outcome is IdentificationOutcome.Matched) {
            charge(outcome.customer)
        } else {
            showResult(PaymentOutcome.toPhase(outcome))
        }
    }

    private suspend fun charge(customer: CustomerReference) {
        val amount = mutableState.value.amount

        if (!active || amount == null || saleRequestId != null) {
            Timber.w("charge skipped: request=%s active=%s", transactionId, active)

            return
        }

        val requestId = newTransactionId()

        saleRequestId = requestId
        mutableState.update { it.copy(phase = Phase.Paying, face = null) }
        Timber.i("charging the identified customer: request=%s identification=%s", requestId, transactionId)

        val outcome =
            try {
                payments.pay(SaleRequest(requestId, transactionId, amount))
            } catch (error: CancellationException) {
                throw error
            } catch (error: RuntimeException) {
                Timber.e(error, "payment failed unexpectedly: request=%s", requestId)
                SaleOutcome.NotConfirmed
            }

        if (outcome is SaleOutcome.Approved) {
            approvedPayment = outcome.paymentId
        }

        showResult(PaymentOutcome.toPhase(outcome, customer))
    }

    private fun isChargeLocked(action: String): Boolean {
        val locked = mutableState.value.phase.holdsCharge

        if (locked) {
            Timber.w("%s refused while a charge is held: request=%s", action, transactionId)
        }

        return locked
    }

    private fun showResult(phase: Phase) {
        if (!active) {
            Timber.w(
                "result after the checkout was closed ignored: request=%s phase=%s",
                transactionId,
                phase.javaClass.simpleName,
            )

            return
        }

        mutableState.update { it.copy(phase = phase, face = null) }
        Timber.i("checkout result: request=%s phase=%s", transactionId, phase.javaClass.simpleName)

        val paid = phase is Phase.Success
        val hold =
            when {
                paid -> timing.successHoldMs
                phase is Phase.Failure && phase.reason.needsVerification -> null
                else -> timing.failureTimeoutMs
            }

        timeoutJob?.cancel()
        timeoutJob =
            hold?.let {
                viewModelScope.launch {
                    delay(it)
                    close(PaymentEvent.Closed(paid))
                }
            }
    }

    private fun startAttempt(amount: Money) {
        timeoutJob?.cancel()
        hintStabilizer.reset()
        processor.startNewTransaction()
        transactionId = newTransactionId()
        saleRequestId = null
        approvedPayment = null
        voidRequestId = null
        mutableState.value = PaymentUiState(amount = amount)
        active = true
        Timber.i("checkout started: request=%s amount=%d %s", transactionId, amount.minor, amount.currency.code)
    }

    /**
     * Ends the checkout. The last state stays on screen while the terminal animates back to
     * amount entry; from now on frames and late backend answers are ignored.
     */
    private fun close(event: PaymentEvent) {
        if (!active) {
            return
        }

        active = false
        timeoutJob?.cancel()
        hintStabilizer.reset()
        mutableEvents.tryEmit(event)
    }
}
