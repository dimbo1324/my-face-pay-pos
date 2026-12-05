package com.company.pos.ui.payment

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import kotlin.math.min

/**
 * Maps a box from the rotated analysis frame to view coordinates: the frame is fitted into the
 * view without cropping (FIT_CENTER, as the camera preview draws it), optionally mirrored.
 */
fun FaceBox.toView(
    frame: FrameSpec,
    view: Size,
): Rect {
    if (frame.width <= 0 || frame.height <= 0) return Rect.Zero
    val scale = min(view.width / frame.width, view.height / frame.height)
    val dx = (view.width - frame.width * scale) / 2f
    val dy = (view.height - frame.height * scale) / 2f
    var l = left * scale + dx
    var r = right * scale + dx
    if (frame.mirrored) {
        val mirroredLeft = view.width - r
        r = view.width - l
        l = mirroredLeft
    }
    return Rect(l, top * scale + dy, r, bottom * scale + dy)
}
