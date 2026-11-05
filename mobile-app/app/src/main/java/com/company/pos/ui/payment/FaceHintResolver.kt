package com.company.pos.ui.payment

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
