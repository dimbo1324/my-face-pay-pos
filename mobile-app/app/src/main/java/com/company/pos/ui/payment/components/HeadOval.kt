package com.company.pos.ui.payment.components

import androidx.compose.ui.geometry.Rect
import kotlin.math.abs
import kotlin.math.max

/**
 * The face oval that follows the customer's head, so a big or a small head, nearer or farther,
 * stays whole inside it. The detector's box covers the face from the brows to the chin; the head
 * is that box grown sideways for the ears, upwards for the forehead and hair and a little
 * downwards for the chin. The oval keeps the scanner's proportions ([ScanGeometry.ASPECT]), is
 * never smaller than [MIN_SHARE] of the full oval nor larger than it, and stays inside the free
 * area of the screen. All rectangles are in the screen's pixels.
 */
object HeadOval {
    /** The head is this many times as wide as the face box. */
    const val WIDTH_GROWTH = 1.3f

    /** Added above the face box, as a share of its height: forehead and hair. */
    const val TOP_GROWTH = 0.45f

    /** Added below the face box, as a share of its height: the chin. */
    const val BOTTOM_GROWTH = 0.12f

    /** The smallest oval, as a share of the full one: a far face still gets a visible oval. */
    const val MIN_SHARE = 0.55f

    /** A move or resize smaller than this share of the oval's height is ignored: no jitter. */
    const val DEAD_BAND = 0.06f

    /** The head around a detected [face] box. */
    fun head(face: Rect): Rect {
        val halfWidth = face.width * WIDTH_GROWTH / 2f

        return Rect(
            face.center.x - halfWidth,
            face.top - face.height * TOP_GROWTH,
            face.center.x + halfWidth,
            face.bottom + face.height * BOTTOM_GROWTH,
        )
    }

    /**
     * The oval that holds [wanted] (a head, or an oval already shown), sized between [MIN_SHARE]
     * of [full] and [full] itself and moved, if needed, to lie inside [bounds]. [full] is the
     * largest oval the free area allows ([ScanGeometry.oval] at full expansion) and [bounds] the
     * room it may use ([ScanGeometry.bounds]); an empty [full] is returned as it is.
     */
    fun fit(
        wanted: Rect,
        full: Rect,
        bounds: Rect,
    ): Rect {
        if (full.isEmpty) return full

        val height =
            max(
                wanted.height,
                wanted.width / ScanGeometry.ASPECT,
            ).coerceIn(full.height * MIN_SHARE, full.height)
        val width = height * ScanGeometry.ASPECT
        val centerX = clamp(wanted.center.x, bounds.left + width / 2f, bounds.right - width / 2f)
        val centerY = clamp(wanted.center.y, bounds.top + height / 2f, bounds.bottom - height / 2f)

        return Rect(centerX - width / 2f, centerY - height / 2f, centerX + width / 2f, centerY + height / 2f)
    }

    /** [target], unless it differs from [previous] by less than [DEAD_BAND]: then [previous]. */
    fun settle(
        previous: Rect?,
        target: Rect,
    ): Rect {
        if (previous == null) return target

        val tolerance = previous.height * DEAD_BAND
        val moved =
            abs(target.center.x - previous.center.x) > tolerance ||
                abs(target.center.y - previous.center.y) > tolerance ||
                abs(target.height - previous.height) > tolerance

        return if (moved) target else previous
    }

    /** [value] within [low]..[high]; the middle when the range is empty. */
    private fun clamp(
        value: Float,
        low: Float,
        high: Float,
    ): Float = if (low > high) (low + high) / 2f else value.coerceIn(low, high)
}

/**
 * Where the oval settled while one face is captured. A new face position moves it (past the dead
 * band); a frame without a face, as while the server works, keeps it where it was, refitted to
 * the current free area; [reset] forgets it once the capture ends.
 */
class HeadOvalTracker {
    private var settled: Rect? = null

    /** The oval for [face] (a box on the screen, or null), or null while there was none yet. */
    fun update(
        face: Rect?,
        full: Rect,
        bounds: Rect,
    ): Rect? {
        if (full.isEmpty) return null

        val kept = settled?.let { HeadOval.fit(it, full, bounds) }
        val next =
            if (face == null || face.isEmpty) {
                kept
            } else {
                HeadOval.settle(kept, HeadOval.fit(HeadOval.head(face), full, bounds))
            }

        settled = next

        return next
    }

    fun reset() {
        settled = null
    }
}
