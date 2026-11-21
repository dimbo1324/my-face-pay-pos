package com.company.pos.ai.model

import android.graphics.RectF

/**
 * Data representation of a detected face bounding box and key landmark points.
 */
data class FaceBoundingBox(
    val rect: RectF,
    val score: Float,
    val landmarks: FloatArray = FloatArray(0),
)

/**
 * Evaluated quality metrics for BestShot selection on client edge.
 */
data class FrameQuality(
    val sharpnessScore: Float,
    val isCentered: Boolean,
)
