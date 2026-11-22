package com.company.pos.ui.designsystem

import android.provider.Settings
import androidx.compose.animation.core.withInfiniteAnimationFrameMillis
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import kotlin.math.PI

/**
 * Decorative motion that costs as little as it can. The terminal shares its weak CPU and GPU with
 * the camera and two models, and an idle screen that redraws 60 times a second takes from them:
 *
 * - [rememberAmbientPhase] advances a slow drift about 20 times a second instead of every frame;
 *   at such a slow speed the eye sees no difference, the GPU draws a third of the frames;
 * - [rememberSweepPosition] runs a short sweep, then rests; while it rests nothing is redrawn;
 * - with the system's animations switched off (accessibility, battery saver) nothing moves.
 *
 * Both read the frame clock through [withInfiniteAnimationFrameMillis], so UI tests treat them like
 * any other infinite animation.
 */
object AmbientMotion {
    /** Milliseconds between two steps of an ambient drift: about 20 steps a second. */
    const val TICK_MS = 50L

    /** The phase, 0 to 2π, of a drift with the given period, stepped at [TICK_MS]. */
    @Composable
    fun rememberAmbientPhase(periodMs: Int): State<Float> {
        val animationsOn = rememberAnimationsOn()

        return produceState(0f, periodMs, animationsOn) {
            if (!animationsOn) return@produceState

            var start = -1L
            var lastStep = -1L

            while (true) {
                withInfiniteAnimationFrameMillis { now ->
                    if (start < 0) start = now

                    if (isStepDue(now, lastStep)) {
                        lastStep = now
                        value = phaseAt(now - start, periodMs)
                    }
                }
            }
        }
    }

    /**
     * Where a light sweep is, from [from] to [to], in a cycle of [sweepMs] moving and [restMs]
     * resting just past the end (out of sight, so a resting sweep is never redrawn).
     */
    @Composable
    fun rememberSweepPosition(
        sweepMs: Int,
        restMs: Int,
        from: Float = -0.3f,
        to: Float = 1.3f,
    ): State<Float> {
        val animationsOn = rememberAnimationsOn()

        return produceState(to, sweepMs, restMs, animationsOn) {
            if (!animationsOn) return@produceState

            var start = -1L

            while (true) {
                withInfiniteAnimationFrameMillis { now ->
                    if (start < 0) start = now

                    val position = sweepAt(now - start, sweepMs, restMs, from, to)

                    if (position != value) value = position
                }
            }
        }
    }

    /** Whether a drift last stepped at [lastStepMs] (negative: never) moves at [nowMs]. */
    fun isStepDue(
        nowMs: Long,
        lastStepMs: Long,
    ): Boolean = lastStepMs < 0 || nowMs - lastStepMs >= TICK_MS

    /** The phase of a drift [elapsedMs] into it. */
    fun phaseAt(
        elapsedMs: Long,
        periodMs: Int,
    ): Float = (2 * PI * (elapsedMs % periodMs) / periodMs).toFloat()

    /** The sweep's position [elapsedMs] into its cycle; [to] while it rests. */
    fun sweepAt(
        elapsedMs: Long,
        sweepMs: Int,
        restMs: Int,
        from: Float,
        to: Float,
    ): Float {
        val inCycle = elapsedMs % (sweepMs + restMs)

        return if (inCycle >= sweepMs) to else from + (to - from) * inCycle / sweepMs
    }

    @Composable
    private fun rememberAnimationsOn(): Boolean {
        val context = LocalContext.current

        return remember(context) {
            Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) > 0f
        }
    }
}
