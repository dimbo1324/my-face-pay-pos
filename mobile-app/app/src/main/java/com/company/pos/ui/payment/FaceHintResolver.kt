package com.company.pos.ui.payment

import com.company.pos.ai.PipelineResult
import kotlin.math.abs

object FaceHintResolver {
    const val MIN_WIDTH_RATIO = 0.30f
    const val MAX_WIDTH_RATIO = 0.75f
    const val MAX_CENTER_OFFSET_RATIO = 0.20f

    fun resolve(
        box: FaceBox,
        frame: FrameSpec,
    ): FaceHint? {
        if (frame.width <= 0 || frame.height <= 0) return null
        val widthRatio = box.width / frame.width
        val centerX = (box.left + box.right) / 2f
        val offsetRatio = abs(centerX - frame.width / 2f) / frame.width
        return when {
            widthRatio < MIN_WIDTH_RATIO -> FaceHint.MOVE_CLOSER
            widthRatio > MAX_WIDTH_RATIO -> FaceHint.MOVE_BACK
            offsetRatio > MAX_CENTER_OFFSET_RATIO -> FaceHint.CENTER_FACE
            else -> null
        }
    }
}

/** Changes the hint only after it holds for several frames in a row, so the text does not flicker. */
class HintStabilizer(
    private val framesRequired: Int = 3,
) {
    private var candidate: FaceHint? = null
    private var count = 0
    private var current: FaceHint? = null

    fun submit(hint: FaceHint?): FaceHint? {
        if (hint == candidate) {
            count++
        } else {
            candidate = hint
            count = 1
        }
        if (count >= framesRequired) current = candidate
        return current
    }

    fun reset() {
        candidate = null
        count = 0
        current = null
    }
}

/** What to tell the person in front of the camera after a frame that is not a best shot. */
sealed interface FaceGuidance {
    /** Where the face is in the frame, when exactly one is followed. */
    val face: FaceTracking?

    /** Nobody is in the frame. */
    data object NoFace : FaceGuidance {
        override val face: FaceTracking? = null
    }

    /** Someone is in the frame; [hint] says how to move, null when the face is placed well. */
    data class Align(
        val hint: FaceHint?,
        override val face: FaceTracking?,
    ) : FaceGuidance
}

/**
 * Turns pipeline results into guidance, the same way for the checkout and the enrollment: the
 * hint changes only after it holds for a few frames, a second person always asks for one person,
 * and losing the face or taking a best shot starts the hint over.
 */
class FaceGuide(
    private val stabilizer: HintStabilizer = HintStabilizer(),
) {
    /** The guidance for [result], or null for a best shot, which is not guided but sent. */
    fun follow(
        result: PipelineResult,
        mirrored: Boolean,
    ): FaceGuidance? =
        when (result) {
            PipelineResult.NoFaceDetected, PipelineResult.BlankFrame -> {
                reset()
                FaceGuidance.NoFace
            }

            PipelineResult.SeveralPeople -> {
                reset()
                FaceGuidance.Align(FaceHint.ONE_PERSON, face = null)
            }

            is PipelineResult.FaceDetected -> {
                val face = track(result, mirrored)

                FaceGuidance.Align(stabilizer.submit(FaceHintResolver.resolve(face.box, face.frame)), face)
            }

            is PipelineResult.Completed -> {
                reset()
                null
            }
        }

    fun reset() {
        stabilizer.reset()
    }

    companion object {
        /** Where [detected] lies in its frame, as the screen draws it. */
        fun track(
            detected: PipelineResult.FaceDetected,
            mirrored: Boolean,
        ): FaceTracking {
            val rect = detected.boundingBox.rect

            return FaceTracking(
                FaceBox(rect.left, rect.top, rect.right, rect.bottom),
                FrameSpec(detected.frameWidth, detected.frameHeight, mirrored),
            )
        }
    }
}
