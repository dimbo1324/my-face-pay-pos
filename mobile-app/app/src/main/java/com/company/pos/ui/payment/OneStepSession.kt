package com.company.pos.ui.payment

import com.company.pos.ai.PipelineResult
import com.company.pos.ai.smile.SmileDetector
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.ai.smile.SmileOutcome
import com.company.pos.ai.smile.SmileProgress
import com.company.pos.ai.smile.SmileSummary
import com.company.pos.domain.CustomerReference
import com.company.pos.domain.Money
import com.company.pos.domain.MonotonicClock
import com.company.pos.domain.SmileCheck

/** Why a one-step attempt starts over after its best shot was taken. */
enum class RestartReason {
    SEVERAL_PEOPLE,
    FACE_LOST,
}

/** What one analysed frame means for a one-step attempt. */
sealed interface OneStepFrame {
    /** Nothing to do: a best shot carries no landmarks. */
    data object Ignored : OneStepFrame

    /** A face was seen; [progress] is null when no smile is required, [confirmedNow] on the confirming frame. */
    data class Face(
        val progress: SmileProgress?,
        val confirmedNow: Boolean,
    ) : OneStepFrame

    /** The face went away or a second person appeared: the smile measurement began again. */
    data class FaceChanged(
        val summary: SmileSummary,
    ) : OneStepFrame

    /** The identified face may no longer be the one in front of the camera: the attempt starts over. */
    data class Restart(
        val reason: RestartReason,
    ) : OneStepFrame
}

/**
 * The state of one live one-step attempt: the smile detector, whether the best shot is taken, and
 * the two things a charge needs, the match and the smile. [chargeable] is the only door to a
 * charge: an explicit match, and the confirmed smile whenever the rule requires one. Not
 * thread-safe: the checkout calls it from the main thread only.
 */
class OneStepSession(
    val identificationId: String,
    val amount: Money?,
    private val smile: SmileCheck,
    private val clock: MonotonicClock,
    private val lostFaceLimitMs: Long = LOST_FACE_LIMIT_MS,
) {
    private val detector = SmileDetector(smile.sensitivity.widening, smile.holdMs)
    private var lastFaceAtMs = 0L

    var bestShotTaken = false
        private set

    var customer: CustomerReference? = null
        private set

    var smileConfirmed = false
        private set

    /** Whether the smile prompt was already spoken in this attempt. */
    var prompted = false

    val smileRequired: Boolean
        get() = smile.required

    val chargeable: Boolean
        get() = customer != null && (!smile.required || smileConfirmed)

    fun bestShotAccepted() {
        bestShotTaken = true
        lastFaceAtMs = clock.elapsedMillis()
    }

    fun matched(customer: CustomerReference) {
        this.customer = customer
    }

    fun meter(): SmileMeter = if (smile.required) detector.meter() else SmileMeter.NONE

    fun summary(outcome: SmileOutcome): SmileSummary = detector.summary(outcome)

    fun observe(result: PipelineResult): OneStepFrame {
        val now = clock.elapsedMillis()

        return when (result) {
            is PipelineResult.Completed -> {
                OneStepFrame.Ignored
            }

            is PipelineResult.FaceDetected -> {
                lastFaceAtMs = now
                offer(result, now)
            }

            PipelineResult.SeveralPeople -> {
                if (bestShotTaken) OneStepFrame.Restart(RestartReason.SEVERAL_PEOPLE) else faceChanged()
            }

            PipelineResult.NoFaceDetected, PipelineResult.BlankFrame -> {
                if (bestShotTaken && now - lastFaceAtMs > lostFaceLimitMs) {
                    OneStepFrame.Restart(RestartReason.FACE_LOST)
                } else {
                    faceChanged()
                }
            }
        }
    }

    private fun offer(
        result: PipelineResult.FaceDetected,
        now: Long,
    ): OneStepFrame {
        if (!smile.required) {
            return OneStepFrame.Face(progress = null, confirmedNow = false)
        }

        val progress = detector.offer(result.boundingBox.landmarks, now)
        val confirmedNow = progress == SmileProgress.CONFIRMED && !smileConfirmed

        if (confirmedNow) {
            smileConfirmed = true
        }

        return OneStepFrame.Face(progress, confirmedNow)
    }

    private fun faceChanged(): OneStepFrame {
        val before = detector.summary(SmileOutcome.FACE_CHANGED)

        detector.reset()
        smileConfirmed = false

        return OneStepFrame.FaceChanged(before)
    }

    companion object {
        /** How long the face may be away after the best shot before the attempt starts over. */
        const val LOST_FACE_LIMIT_MS = 1_000L
    }
}
