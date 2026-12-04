package com.company.pos.ui.enrollment

import androidx.camera.core.ImageProxy
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.CameraWatchdog
import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.ai.PipelineResult
import com.company.pos.data.network.WallClock
import com.company.pos.data.repository.EnrollmentAttempt
import com.company.pos.data.repository.EnrollmentRepository
import com.company.pos.domain.EnrollmentConsent
import com.company.pos.domain.EnrollmentOutcome
import com.company.pos.domain.EnrollmentRefusal
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.MonotonicClock
import com.company.pos.domain.SystemMonotonicClock
import com.company.pos.ui.payment.FaceGuidance
import com.company.pos.ui.payment.FaceGuide
import com.company.pos.ui.payment.FaceHint
import com.company.pos.utils.CloseOnceImageProxy
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.DelicateCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import timber.log.Timber

/** Where the operator is in one enrollment. */
sealed interface EnrollmentPhase {
    /** Nothing is captured until the operator confirms the customer agreed. */
    data object Consent : EnrollmentPhase

    data object WaitingForFace : EnrollmentPhase

    data class Aligning(
        val hint: FaceHint?,
    ) : EnrollmentPhase

    data object Sending : EnrollmentPhase

    /** [reference] is the end of the pseudonymous user id, enough to tell two people apart. */
    data class Enrolled(
        val reference: String,
    ) : EnrollmentPhase

    data object AlreadyEnrolled : EnrollmentPhase

    data class Refused(
        val reason: EnrollmentRefusal,
    ) : EnrollmentPhase

    /** The answer was lost; [EnrollmentViewModel.resend] repeats the very same request. */
    data object Unconfirmed : EnrollmentPhase

    /** Whether camera frames are wanted in this phase. */
    val acceptsFrames: Boolean get() = this is WaitingForFace || this is Aligning
}

/**
 * Operator mode: registers the person in front of the terminal through the same camera and
 * pipeline as a checkout, so the enrolled face is taken in the conditions it will be recognised
 * in. Every attempt has its own request id and idempotency key; a resend after a lost answer
 * reuses both and the same capture, so the gateway can never enroll the face twice. The capture
 * is held in memory only while its answer is unknown and is dropped as soon as the attempt ends.
 */
class EnrollmentViewModel(
    private val processor: FaceFrameProcessor,
    private val enrollments: EnrollmentRepository,
    private val clock: WallClock,
    val consentVersion: String,
    monotonic: MonotonicClock = SystemMonotonicClock(),
    private val newId: () -> String = { UUID.randomUUID().toString() },
) : ViewModel() {
    private val mutableState = MutableStateFlow<EnrollmentPhase>(EnrollmentPhase.Consent)
    private val faceGuide = FaceGuide()
    private val cameraWatchdog = CameraWatchdog(monotonic, CameraWatchdog.DEFAULT_BLANK_TIMEOUT_MS)
    private val inFlight = AtomicBoolean(false)
    private var attempt: EnrollmentAttempt? = null
    private var consent: EnrollmentConsent? = null
    private var capture: FaceCapture? = null
    private var sending: Job? = null

    /** Counts the attempts, so that a frame or an answer of an earlier one is dropped. */
    @Volatile
    private var generation = 0

    val state: StateFlow<EnrollmentPhase> = mutableState.asStateFlow()

    /** The operator confirms that the customer accepted the consent text; capture starts. */
    fun confirmConsent() {
        if (mutableState.value != EnrollmentPhase.Consent) {
            return
        }

        val started = EnrollmentAttempt(requestId = newId(), idempotencyKey = newId())

        abandon()
        attempt = started
        consent = EnrollmentConsent(consentVersion, clock.now())
        processor.startNewTransaction()
        mutableState.value = EnrollmentPhase.WaitingForFace
        Timber.i("enrollment started: request=%s consent=%s", started.requestId, consentVersion)
    }

    /** CameraX entry point. Every frame is closed exactly once, whatever happens. */
    @OptIn(DelicateCoroutinesApi::class)
    fun onFrame(image: ImageProxy) {
        if (!mutableState.value.acceptsFrames || !inFlight.compareAndSet(false, true)) {
            image.close()

            return
        }

        val mine = generation

        // Started atomically: a coroutine cancelled before it runs would skip its finally and keep
        // the frame, and CameraX delivers no further frame until it is closed.
        viewModelScope.launch(start = CoroutineStart.ATOMIC) {
            val frame = CloseOnceImageProxy(image)

            try {
                handle(processor.processFrame(frame), mine)
            } catch (error: CancellationException) {
                throw error
            } catch (error: RuntimeException) {
                Timber.e(error, "enrollment frame processing failed: request=%s", attempt?.requestId)

                if (mine == generation) {
                    finish(EnrollmentPhase.Refused(EnrollmentRefusal.REJECTED))
                }
            } finally {
                inFlight.set(false)
                frame.close()
            }
        }
    }

    /** Sends the same capture again under the same request id and key, after a lost answer. */
    fun resend() {
        val held = capture

        if (mutableState.value != EnrollmentPhase.Unconfirmed || held == null) {
            return
        }

        Timber.i("enrollment resent: request=%s", attempt?.requestId)
        send(held, generation)
    }

    /** Ends the attempt and goes back to the consent step, for the next person or a new try. */
    fun startOver() {
        if (mutableState.value == EnrollmentPhase.Sending) {
            Timber.w("start over refused while an enrollment is being sent: request=%s", attempt?.requestId)

            return
        }

        abandon()
        mutableState.value = EnrollmentPhase.Consent
    }

    /** Leaves operator mode; nothing of the attempt is kept. */
    fun close() {
        val phase = mutableState.value

        if (phase == EnrollmentPhase.Unconfirmed || phase == EnrollmentPhase.Sending) {
            // The gateway may have enrolled the face; a later attempt with a new key then gets
            // "already enrolled", never a second user.
            Timber.w("enrollment closed with its answer unknown: request=%s", attempt?.requestId)
        }

        abandon()
        mutableState.value = EnrollmentPhase.Consent
    }

    private fun handle(
        result: PipelineResult,
        mine: Int,
    ) {
        if (mine != generation || !mutableState.value.acceptsFrames) {
            return
        }

        if (cameraWatchdog.observe(result)) {
            Timber.w("camera delivers only blank frames, nothing sent: request=%s", attempt?.requestId)
            finish(EnrollmentPhase.Refused(EnrollmentRefusal.CAMERA_UNAVAILABLE))

            return
        }

        if (result is PipelineResult.Completed) {
            capture = result.capture
            faceGuide.reset()
            send(result.capture, mine)

            return
        }

        faceGuide.follow(result, mirrored = false)?.let { guidance ->
            mutableState.value =
                when (guidance) {
                    FaceGuidance.NoFace -> EnrollmentPhase.WaitingForFace
                    is FaceGuidance.Align -> EnrollmentPhase.Aligning(guidance.hint)
                }
        }
    }

    private fun send(
        held: FaceCapture,
        mine: Int,
    ) {
        val current = attempt ?: return
        val agreed = consent ?: return

        mutableState.value = EnrollmentPhase.Sending
        sending =
            viewModelScope.launch {
                val outcome =
                    try {
                        enrollments.enroll(held, agreed, current)
                    } catch (error: CancellationException) {
                        throw error
                    } catch (error: RuntimeException) {
                        Timber.e(error, "enrollment failed unexpectedly: request=%s", current.requestId)
                        EnrollmentOutcome.Unconfirmed
                    }

                if (mine != generation) {
                    Timber.w("enrollment answer of an earlier attempt dropped: request=%s", current.requestId)

                    return@launch
                }

                finish(toPhase(outcome))
            }
    }

    private fun finish(phase: EnrollmentPhase) {
        if (phase != EnrollmentPhase.Unconfirmed) {
            capture = null
        }

        mutableState.value = phase
        Timber.i("enrollment result: request=%s phase=%s", attempt?.requestId, phase.javaClass.simpleName)
    }

    private fun abandon() {
        generation += 1
        sending?.cancel()
        sending = null
        capture = null
        attempt = null
        consent = null
        faceGuide.reset()
        cameraWatchdog.reset()
    }

    private companion object {
        const val REFERENCE_CHARS = 8

        fun toPhase(outcome: EnrollmentOutcome): EnrollmentPhase =
            when (outcome) {
                is EnrollmentOutcome.Enrolled -> EnrollmentPhase.Enrolled(outcome.userId.takeLast(REFERENCE_CHARS))
                EnrollmentOutcome.AlreadyEnrolled -> EnrollmentPhase.AlreadyEnrolled
                is EnrollmentOutcome.Refused -> EnrollmentPhase.Refused(outcome.reason)
                EnrollmentOutcome.Unconfirmed -> EnrollmentPhase.Unconfirmed
            }
    }
}
