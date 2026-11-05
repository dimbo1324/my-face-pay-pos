package com.company.pos.ai.model

import android.graphics.RectF

/**
 * Data representation of a detected face bounding box and key landmark points.
 */
data class FaceBoundingBox(
    val rect: RectF,
    val score: Float,
    val landmarks: List<Pair<Float, Float>> = emptyList(),
)

/**
 * Result of the local anti-spoofing check.
 */
enum class LivenessStatus {
    IDLE,
    PROCESSING,
    REAL,
    SPOOF,
    TIMEOUT,
}

/**
 * Evaluated quality metrics for BestShot selection on client edge.
 */
data class FrameQuality(
    val sharpnessScore: Float,
    val faceAreaRatio: Float,
    val isCentered: Boolean,
    val pitch: Float = 0f,
    val yaw: Float = 0f,
    val roll: Float = 0f,
)
