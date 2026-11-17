package com.company.pos.ai

/** A face as the policy sees it: its box in the coordinates of the frame. */
data class FaceRegion(
    val left: Float,
    val top: Float,
    val right: Float,
    val bottom: Float,
) {
    val width: Float get() = (right - left).coerceAtLeast(0f)
    val height: Float get() = (bottom - top).coerceAtLeast(0f)
    val area: Float get() = width * height
    val centerX: Float get() = (left + right) / 2f
    val centerY: Float get() = (top + bottom) / 2f
}

/** Which of the faces in a frame, if any, is the customer who is paying. */
sealed interface FaceSelection {
    /** Nobody is in the frame. */
    data object NoFace : FaceSelection

    /** One face is the customer: [index] is its position in the list that was given. */
    data class Single(
        val index: Int,
    ) : FaceSelection

    /**
     * Another person stands about as close as the customer. Which of them is paying cannot be
     * told from the picture, and charging the wrong one is the worst mistake the product can
     * make, so nobody is chosen and nothing is sent.
     */
    data object SeveralPeople : FaceSelection
}

/**
 * Chooses the face of the customer. The rear camera points past the cashier at the queue, and the
 * detector ranks faces by confidence, not by size: a sharp frontal face of the person behind can
 * outrank the customer at an angle. So the customer is the largest face, and if a second face is
 * nearly as large the frame is refused.
 *
 * [otherFaceRatio] is the area of a second face, as a share of the largest, from which it counts
 * as a second person. It is a starting value, to be calibrated on the terminal in the office.
 */
class PrimaryFacePolicy(
    private val otherFaceRatio: Float = DEFAULT_OTHER_FACE_RATIO,
) {
    init {
        require(otherFaceRatio > 0f && otherFaceRatio <= 1f) { "The ratio must be above zero and at most one" }
    }

    fun choose(faces: List<FaceRegion>): FaceSelection {
        val usable = faces.withIndex().filter { it.value.area > 0f }

        if (usable.isEmpty()) {
            return FaceSelection.NoFace
        }

        val largest = usable.maxBy { it.value.area }
        val crowded =
            usable.any { it.index != largest.index && it.value.area >= largest.value.area * otherFaceRatio }

        return if (crowded) FaceSelection.SeveralPeople else FaceSelection.Single(largest.index)
    }

    companion object {
        const val DEFAULT_OTHER_FACE_RATIO = 0.4f
    }
}
