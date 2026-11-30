package com.company.pos.ui.payment.components

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import com.company.pos.ui.payment.PaymentUiState.Phase
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin

/**
 * The tick ring around the face oval: short marks standing on the oval's outside edge, like a
 * dial. A place on the ring is a fraction of the way round, 0 at the top, growing clockwise.
 * Progress lights the marks from the top down both sides at once, so the ring fills
 * symmetrically and closes at the chin; while the server verifies, a soft wave runs round the
 * marks. Every mark is computed on the oval itself, so nothing ever leaves its outline.
 */
object ScanRing {
    const val TICKS = 72
    private const val EDGE = 0.08f
    private const val WAVE_SPAN = 0.14f
    private const val FULL_TURN = (2.0 * Math.PI).toFloat()
    private const val QUARTER_TURN = (Math.PI / 2.0).toFloat()

    /** The place of mark [index] on the ring. */
    fun position(index: Int): Float = index.toFloat() / TICKS

    /** The point of the oval's outline at [position]. */
    fun anchor(
        oval: Rect,
        position: Float,
    ): Offset {
        val angle = angle(position)

        return Offset(oval.center.x + oval.width / 2f * cos(angle), oval.center.y + oval.height / 2f * sin(angle))
    }

    /** The unit vector across the outline at [position], pointing out of the oval. */
    fun outward(
        oval: Rect,
        position: Float,
    ): Offset {
        val angle = angle(position)
        val x = oval.height / 2f * cos(angle)
        val y = oval.width / 2f * sin(angle)
        val length = hypot(x, y)

        return Offset(x / length, y / length)
    }

    /** How lit the mark at [position] is, 0 to 1, for a ring filled to [progress]. */
    fun lit(
        position: Float,
        progress: Float,
    ): Float {
        val fromTop = 2f * minOf(position, 1f - position)

        return ((progress * (1f + EDGE) - fromTop) / EDGE).coerceIn(0f, 1f)
    }

    /** The strength of the verification wave at [position] while its crest is at [crest]. */
    fun wave(
        position: Float,
        crest: Float,
    ): Float {
        val gap = abs(position - crest) % 1f
        val distance = minOf(gap, 1f - gap)
        val strength = (1f - distance / WAVE_SPAN).coerceAtLeast(0f)

        return strength * strength
    }

    /** Whether the server is working on the payment, so the wave runs round the ring. */
    fun isWorking(phase: Phase): Boolean =
        phase == Phase.Processing || phase == Phase.Paying || phase == Phase.Resuming || phase == Phase.Voiding

    private fun angle(position: Float): Float = position * FULL_TURN - QUARTER_TURN
}
