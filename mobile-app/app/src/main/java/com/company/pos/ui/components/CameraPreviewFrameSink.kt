package com.company.pos.ui.components

import android.graphics.Bitmap
import android.widget.ImageView
import androidx.camera.core.ImageProxy
import com.company.pos.domain.MonotonicClock
import com.company.pos.utils.YuvPlanes
import com.company.pos.utils.YuvThumbnail
import timber.log.Timber

/**
 * Draws analysis frames on [view] when the camera runs without a preview stream: at most one in
 * [intervalMs], a half-size picture rotated upright and mirrored for the front lens. The frame
 * stays untouched; call this before it is handed on, while it is still open. Used by the camera's
 * analysis thread only, except for [bitmaps] being shown on the main thread; two bitmaps take
 * turns so a picture is never written while it is on screen.
 */
class CameraPreviewFrameSink(
    private val view: ImageView,
    private val clock: MonotonicClock,
    private val intervalMs: Long = DEFAULT_INTERVAL_MS,
) {
    private var lastShownAt = Long.MIN_VALUE / 2
    private var pixels = IntArray(0)
    private val bitmaps = arrayOfNulls<Bitmap>(2)
    private var next = 0
    private var failureLogged = false

    fun show(
        image: ImageProxy,
        mirror: Boolean,
    ) {
        val now = clock.elapsedMillis()

        if (now - lastShownAt < intervalMs) return

        lastShownAt = now

        runCatching { draw(image, mirror) }.onFailure {
            if (!failureLogged) {
                failureLogged = true
                Timber.w(it, "camera preview frame could not be drawn")
            }
        }
    }

    private fun draw(
        image: ImageProxy,
        mirror: Boolean,
    ) {
        val planes = image.planes
        val frame =
            YuvPlanes(
                width = image.width,
                height = image.height,
                y = planes[0].buffer,
                yRowStride = planes[0].rowStride,
                u = planes[1].buffer,
                v = planes[2].buffer,
                uvRowStride = planes[1].rowStride,
                uvPixelStride = planes[1].pixelStride,
            )
        val rotation = image.imageInfo.rotationDegrees
        val (width, height) = YuvThumbnail.sizeOf(frame.width, frame.height, rotation)

        if (pixels.size < width * height) pixels = IntArray(width * height)

        YuvThumbnail.toArgb(frame, rotation, mirror, pixels)

        val bitmap = bitmapFor(width, height)

        bitmap.setPixels(pixels, 0, width, 0, 0, width, height)
        view.post { view.setImageBitmap(bitmap) }
    }

    private fun bitmapFor(
        width: Int,
        height: Int,
    ): Bitmap {
        next = 1 - next

        val existing = bitmaps[next]

        if (existing != null && existing.width == width && existing.height == height) return existing

        return Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { bitmaps[next] = it }
    }

    companion object {
        const val DEFAULT_INTERVAL_MS = 100L
    }
}
