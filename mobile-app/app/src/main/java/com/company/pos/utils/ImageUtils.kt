package com.company.pos.utils

import android.graphics.Bitmap
import android.graphics.ImageFormat
import androidx.camera.core.ImageProxy
import com.company.pos.domain.ContextView
import java.io.ByteArrayOutputStream

/**
 * High-performance image conversion and processing utilities for POS hardware.
 * Optimized to minimize GC allocation spikes on 1GB RAM devices.
 */
object ImageUtils {
    /**
     * Converts a CameraX frame (YUV_420_888) into an upright ARGB bitmap in one pass, honouring
     * the row and pixel strides of its planes. [buffers] is reused from frame to frame, so the
     * only allocation is the bitmap itself.
     */
    @androidx.annotation.OptIn(androidx.camera.core.ExperimentalGetImage::class)
    fun imageProxyToBitmap(
        imageProxy: ImageProxy,
        buffers: FrameBuffers = FrameBuffers(),
    ): Bitmap? {
        if (imageProxy.image == null) return null
        if (imageProxy.format != ImageFormat.YUV_420_888) return null

        val planes = imageProxy.planes
        val frame =
            YuvPlanes(
                width = imageProxy.width,
                height = imageProxy.height,
                y = planes[0].buffer,
                yRowStride = planes[0].rowStride,
                u = planes[1].buffer,
                v = planes[2].buffer,
                uvRowStride = planes[1].rowStride,
                uvPixelStride = planes[1].pixelStride,
            )
        val argb = buffers.argb(frame.width * frame.height)
        val (width, height) = YuvConverter.toArgb(frame, imageProxy.imageInfo.rotationDegrees, argb)

        return buffers.bitmap(width, height).apply { setPixels(argb, 0, width, 0, 0, width, height) }
    }

    /** How the camera lays a frame out; logged whenever it changes, so a device can be diagnosed from its log. */
    @androidx.annotation.OptIn(androidx.camera.core.ExperimentalGetImage::class)
    fun layoutOf(imageProxy: ImageProxy): String? {
        if (imageProxy.image == null) return null

        val planes = imageProxy.planes

        return "%dx%d format=%d rotation=%d yRowStride=%d uvRowStride=%d uvPixelStride=%d".format(
            java.util.Locale.ROOT,
            imageProxy.width,
            imageProxy.height,
            imageProxy.format,
            imageProxy.imageInfo.rotationDegrees,
            planes[0].rowStride,
            planes[1].rowStride,
            planes[1].pixelStride,
        )
    }

    /**
     * Encodes the wide view around the face as a JPEG for the server's liveness check, at a
     * quality high enough to keep the texture of a screen or a printout. Null when the bitmap
     * cannot be encoded; the server then refuses the liveness check, it never passes it.
     */
    fun toContextView(bitmap: Bitmap): ContextView? {
        val output = ByteArrayOutputStream()

        if (!bitmap.compress(Bitmap.CompressFormat.JPEG, CONTEXT_JPEG_QUALITY, output)) return null

        return output
            .toByteArray()
            .takeIf { it.isNotEmpty() }
            ?.let { ContextView(it, bitmap.width, bitmap.height) }
    }

    private const val CONTEXT_JPEG_QUALITY = 95
    private const val RGB_CHANNELS = 3
    private const val RED_SHIFT = 16
    private const val GREEN_SHIFT = 8
    private const val BYTE_MASK = 0xFF
    private const val SHARPNESS_SCALED_WIDTH = 128
    private const val LUMA_RED_WEIGHT = 0.299f
    private const val LUMA_GREEN_WEIGHT = 0.587f
    private const val LUMA_BLUE_WEIGHT = 0.114f
    private const val LAPLACIAN_CENTER_WEIGHT = -4

    /**
     * Packs a bitmap into tightly packed 8-bit RGB (row by row, no alpha), the wire format of
     * the face crop. The caller owns the bitmap; the bytes exist only for one request.
     */
    fun toRgb24(bitmap: Bitmap): ByteArray {
        val width = bitmap.width
        val height = bitmap.height
        val pixels = IntArray(width * height)
        val rgb = ByteArray(pixels.size * RGB_CHANNELS)

        bitmap.getPixels(pixels, 0, width, 0, 0, width, height)

        pixels.forEachIndexed { index, pixel ->
            rgb[index * RGB_CHANNELS] = (pixel shr RED_SHIFT).toByte()
            rgb[index * RGB_CHANNELS + 1] = (pixel shr GREEN_SHIFT).toByte()
            rgb[index * RGB_CHANNELS + 2] = pixel.toByte()
        }

        return rgb
    }

    /**
     * Calculates Laplacian variance score on a bitmap for sharpness evaluation (BestShot).
     * High variance = sharp image; Low variance = blurry image.
     */
    fun calculateSharpnessScore(bitmap: Bitmap): Float {
        val scaledWidth = SHARPNESS_SCALED_WIDTH
        val scaledHeight = (bitmap.height * (SHARPNESS_SCALED_WIDTH.toFloat() / bitmap.width)).toInt()
        if (scaledHeight <= 0) return 0f

        val scaled = Bitmap.createScaledBitmap(bitmap, scaledWidth, scaledHeight, false)
        val pixels = IntArray(scaledWidth * scaledHeight)
        scaled.getPixels(pixels, 0, scaledWidth, 0, 0, scaledWidth, scaledHeight)
        // A bitmap that already has the size comes back as itself, and it belongs to the caller.
        if (scaled !== bitmap) scaled.recycle()

        // Gray values
        val grays =
            FloatArray(pixels.size) { i ->
                val color = pixels[i]
                val r = (color shr RED_SHIFT) and BYTE_MASK
                val g = (color shr GREEN_SHIFT) and BYTE_MASK
                val b = color and BYTE_MASK
                LUMA_RED_WEIGHT * r + LUMA_GREEN_WEIGHT * g + LUMA_BLUE_WEIGHT * b
            }

        // Apply 3x3 Laplacian operator filter
        var sum = 0.0
        var sqSum = 0.0
        var count = 0

        for (y in 1 until scaledHeight - 1) {
            for (x in 1 until scaledWidth - 1) {
                val idx = y * scaledWidth + x
                val laplacian = (
                    LAPLACIAN_CENTER_WEIGHT * grays[idx] +
                        grays[idx - 1] + grays[idx + 1] +
                        grays[idx - scaledWidth] + grays[idx + scaledWidth]
                )
                sum += laplacian
                sqSum += laplacian * laplacian
                count++
            }
        }

        if (count == 0) return 0f
        val mean = sum / count
        return ((sqSum / count) - (mean * mean)).toFloat()
    }
}

/**
 * Buffers one pipeline reuses for every frame, so that analysing a frame does not allocate
 * megabytes of garbage on a device with 1 GB of memory. Not thread-safe: one frame at a time.
 */
class FrameBuffers {
    private var pixels = IntArray(0)
    private var frame: Bitmap? = null

    /**
     * The frame bitmap, mutable and reused while the size stays the same: a camera frame no longer
     * costs a 1.2 MB allocation. It belongs to these buffers and is overwritten by the next frame,
     * so whoever keeps a part of it copies that part (the best-shot selector does); it is never
     * recycled by its users.
     */
    fun bitmap(
        width: Int,
        height: Int,
    ): Bitmap {
        val current = frame

        if (current != null && !current.isRecycled && current.width == width && current.height == height) {
            return current
        }

        current?.recycle()

        return Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { frame = it }
    }

    /** An int buffer of at least [size] entries; grows once, to the size of the camera frame. */
    fun argb(size: Int): IntArray {
        if (pixels.size < size) {
            pixels = IntArray(size)
        }

        return pixels
    }
}
