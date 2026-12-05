package com.company.pos.ui.payment.components

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.theme.PosColors

/** Where the face oval sits on the screen and how its ring looks; shared by the overlay and tests. */
object ScanGeometry {
    const val ASPECT = 0.78f

    /** The oval is never wider than this share of the screen, however much room there is. */
    const val MAX_WIDTH_RATIO = 0.86f

    /** The invitation oval is this share of the full one. */
    const val INVITE_SCALE = 0.55f
    private const val MARGIN_RATIO = 0.03f
    private const val FALLBACK_TOP_RATIO = 0.22f
    private const val FALLBACK_BOTTOM_RATIO = 0.78f

    /** The free area guessed before the real layout is measured. */
    fun fallbackFreeArea(canvas: Size): Rect =
        Rect(0f, canvas.height * FALLBACK_TOP_RATIO, canvas.width, canvas.height * FALLBACK_BOTTOM_RATIO)

    /**
     * The oval between its small "invitation" form ([expansion] = 0) and the full scanner
     * ([expansion] = 1), both centred in [freeArea]: the strip between the top content and the
     * bottom content, in the canvas' coordinates. The full oval is as large as the free area,
     * deflated by [margin] on every side (room for the ring marks), and at most [MAX_WIDTH_RATIO] of the
     * screen wide; it therefore never touches what lies outside [freeArea]. A free area too small for the
     * margin yields an empty oval at its centre.
     */
    fun oval(
        freeArea: Rect,
        canvas: Size,
        expansion: Float,
        margin: Float = canvas.width * MARGIN_RATIO,
    ): Rect {
        val room = bounds(freeArea, canvas, margin)

        if (!(room.width > 0f && room.height > 0f)) {
            return Rect(freeArea.center, 0f)
        }

        val fullHeight = minOf(room.height, minOf(room.width, canvas.width * MAX_WIDTH_RATIO) / ASPECT)
        val t = expansion.coerceIn(0f, 1f)
        val height = fullHeight * (INVITE_SCALE + (1f - INVITE_SCALE) * t)
        val width = height * ASPECT
        val center = room.center

        return Rect(center.x - width / 2f, center.y - height / 2f, center.x + width / 2f, center.y + height / 2f)
    }

    /**
     * The room any oval may use: the part of [freeArea] on the canvas, deflated by [margin] on
     * every side for the ring marks. May be empty (zero or negative size) on a tiny screen.
     */
    fun bounds(
        freeArea: Rect,
        canvas: Size,
        margin: Float = canvas.width * MARGIN_RATIO,
    ): Rect {
        val usable = Rect(Offset.Zero, canvas).intersect(freeArea)

        return Rect(usable.left + margin, usable.top + margin, usable.right - margin, usable.bottom - margin)
    }

    /** Whether the ring currently shows the customer's smile and not the phase. */
    fun isMeasuringSmile(
        phase: Phase,
        smile: SmileMeter,
    ): Boolean = phase == Phase.ConfirmSmile || (phase is Phase.Aligning && smile.level > 0f)

    private fun isSmileConfirmed(
        phase: Phase,
        smile: SmileMeter,
    ): Boolean =
        smile.level >= 1f &&
            smile.hold >= 1f &&
            (phase == Phase.ConfirmSmile || phase is Phase.Aligning || phase == Phase.Processing)

    /** How full the progress ring is: the time the smile was held while it is measured. */
    fun progress(
        phase: Phase,
        smile: SmileMeter = SmileMeter.NONE,
    ): Float =
        when {
            isSmileConfirmed(phase, smile) -> 1f
            isMeasuringSmile(phase, smile) -> smile.hold
            else -> phaseProgress(phase)
        }

    /** The ring colour: from caution towards success as the smile widens, success once held. */
    fun ringColor(
        phase: Phase,
        colors: PosColors,
        smile: SmileMeter = SmileMeter.NONE,
    ): Color =
        when {
            isSmileConfirmed(phase, smile) -> colors.success
            isMeasuringSmile(phase, smile) -> lerp(colors.caution, colors.success, smile.level)
            else -> phaseColor(phase, colors)
        }

    private fun phaseProgress(phase: Phase): Float =
        when (phase) {
            Phase.WaitingForFace -> 0f

            is Phase.Aligning -> if (phase.hint == null) 0.72f else 0.28f

            Phase.ConfirmSmile -> 0f

            Phase.Processing,
            Phase.Paying,
            Phase.Resuming,
            Phase.Voiding,
            is Phase.Success,
            is Phase.Voided,
            is Phase.Failure,
            -> 1f
        }

    private fun phaseColor(
        phase: Phase,
        colors: PosColors,
    ): Color =
        when (phase) {
            Phase.WaitingForFace -> colors.accent
            is Phase.Aligning -> if (phase.hint != null) colors.caution else colors.accent
            Phase.Processing, Phase.Paying, Phase.Resuming, Phase.Voiding -> colors.accent
            Phase.ConfirmSmile -> colors.caution
            is Phase.Success, is Phase.Voided -> colors.success
            is Phase.Failure -> colors.danger
        }
}
