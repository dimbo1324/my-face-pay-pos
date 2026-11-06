package com.company.pos.ui.payment

import androidx.camera.core.ImageProxy
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.ai.PipelineResult
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.Money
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

/** How long results stay on screen before the terminal moves on by itself. */
data class PaymentTiming(
    val successHoldMs: Long = 4_500L,
    val failureTimeoutMs: Long = 20_000L,
)

/**
 * One face checkout: frames → alignment hints → best shot → server decision → result.
 * The screen is closed through [events]; the terminal decides what comes next.
 */
class PaymentViewModel(
    private val processor: FaceFrameProcessor,
    private val repository: IdentificationRepository,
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

    @Volatile
    private var active = false

    val state: StateFlow<PaymentUiState> = mutableState.asStateFlow()

    val events: SharedFlow<PaymentEvent> = mutableEvents.asSharedFlow()

    fun begin(
        amount: Money,
        mirrored: Boolean,
    ) {
        this.mirrored = mirrored
        startAttempt(amount)
    }

    fun retry() {
        val amount = mutableState.value.amount ?: return

        Timber.i("checkout retry: request=%s", transactionId)
        startAttempt(amount)
    }

    fun cancel() {
        Timber.i("checkout cancelled: request=%s phase=%s", transactionId, mutableState.value.phase)
        close(PaymentEvent.Closed(paid = false))
    }

    /** The customer or cashier chooses card, phone or QR instead of the face. */
    fun payAnotherWay() {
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

        showResult(PaymentOutcome.toPhase(repository.identify(capture, transactionId)))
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
        val hold = if (paid) timing.successHoldMs else timing.failureTimeoutMs

        timeoutJob?.cancel()
        timeoutJob =
            viewModelScope.launch {
                delay(hold)
                close(PaymentEvent.Closed(paid))
            }
    }

    private fun startAttempt(amount: Money) {
        timeoutJob?.cancel()
        hintStabilizer.reset()
        processor.startNewTransaction()
        transactionId = newTransactionId()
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
