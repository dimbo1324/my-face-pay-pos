package com.company.pos.utils

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageFormat
import android.graphics.Matrix
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.YuvImage
import androidx.camera.core.ImageProxy
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.min

/**
 * High-performance image conversion and processing utilities for POS hardware.
 * Optimized to minimize GC allocation spikes on 1GB RAM devices.
 */
object ImageUtils {
    /**
     * Converts CameraX ImageProxy (YUV_420_888) to a rotated RGB Bitmap.
     */
    @androidx.annotation.OptIn(androidx.camera.core.ExperimentalGetImage::class)
    fun imageProxyToBitmap(imageProxy: ImageProxy): Bitmap? {
        val image = imageProxy.image ?: return null
        if (imageProxy.format != ImageFormat.YUV_420_888) return null

        val nv21Bytes = yuv420ToNv21(imageProxy)
        val yuvImage =
            YuvImage(
                nv21Bytes,
                ImageFormat.NV21,
                imageProxy.width,
                imageProxy.height,
                null,
            )

        val out = ByteArrayOutputStream()
        yuvImage.compressToJpeg(Rect(0, 0, imageProxy.width, imageProxy.height), 80, out)
        val imageBytes = out.toByteArray()
        val bitmap = BitmapFactory.decodeByteArray(imageBytes, 0, imageBytes.size) ?: return null

        val rotationDegrees = imageProxy.imageInfo.rotationDegrees
        return if (rotationDegrees != 0) {
            rotateBitmap(bitmap, rotationDegrees.toFloat())
        } else {
            bitmap
        }
    }

    /**
     * Rotates a Bitmap by degrees.
     */
    fun rotateBitmap(
        bitmap: Bitmap,
        degrees: Float,
    ): Bitmap {
        val matrix = Matrix().apply { postRotate(degrees) }
        val rotated = Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, matrix, true)
        if (rotated != bitmap) {
            bitmap.recycle()
        }
        return rotated
    }

    /**
     * Efficiently extracts NV21 byte array from YUV_420_888 planes.
     */
    private fun yuv420ToNv21(imageProxy: ImageProxy): ByteArray {
        val yPlane = imageProxy.planes[0]
        val uPlane = imageProxy.planes[1]
        val vPlane = imageProxy.planes[2]

        val yBuffer: ByteBuffer = yPlane.buffer
        val uBuffer: ByteBuffer = uPlane.buffer
        val vBuffer: ByteBuffer = vPlane.buffer

        val ySize = yBuffer.remaining()
        val uSize = uBuffer.remaining()
        val vSize = vBuffer.remaining()

        val nv21 = ByteArray(ySize + (imageProxy.width * imageProxy.height / 2))

        // Copy Y plane
        yBuffer.get(nv21, 0, ySize)

        // Interleave V and U planes for NV21
        val vRowStride = vPlane.rowStride
        val vPixelStride = vPlane.pixelStride
        val uPixelStride = uPlane.pixelStride

        var offset = ySize
        val width = imageProxy.width
        val height = imageProxy.height

        for (row in 0 until height / 2) {
            for (col in 0 until width / 2) {
                val vIndex = row * vRowStride + col * vPixelStride
                val uIndex = row * uPlane.rowStride + col * uPixelStride

                nv21[offset++] = vBuffer.get(vIndex)
                nv21[offset++] = uBuffer.get(uIndex)
            }
        }

        return nv21
    }

    /**
     * Crops a face bounding box from source Bitmap with percentage margin padding.
     */
    fun cropFaceRegion(
        source: Bitmap,
        rect: RectF,
        marginPercent: Float = 0.2f,
    ): Bitmap? {
        val width = source.width
        val height = source.height

        val rectWidth = rect.width()
        val rectHeight = rect.height()

        val marginX = rectWidth * marginPercent
        val marginY = rectHeight * marginPercent

        val left = max(0, (rect.left - marginX).toInt())
        val top = max(0, (rect.top - marginY).toInt())
        val right = min(width, (rect.right + marginX).toInt())
        val bottom = min(height, (rect.bottom + marginY).toInt())

        val cropWidth = right - left
        val cropHeight = bottom - top

        if (cropWidth <= 0 || cropHeight <= 0) return null

        return Bitmap.createBitmap(source, left, top, cropWidth, cropHeight)
    }

    /**
     * Calculates Laplacian variance score on a bitmap for sharpness evaluation (BestShot).
     * High variance = sharp image; Low variance = blurry image.
     */
    fun calculateSharpnessScore(bitmap: Bitmap): Float {
        val scaledWidth = 128
        val scaledHeight = (bitmap.height * (128f / bitmap.width)).toInt()
        if (scaledHeight <= 0) return 0f

        val scaled = Bitmap.createScaledBitmap(bitmap, scaledWidth, scaledHeight, false)
        val pixels = IntArray(scaledWidth * scaledHeight)
        scaled.getPixels(pixels, 0, scaledWidth, 0, 0, scaledWidth, scaledHeight)
        scaled.recycle()

        // Gray values
        val grays =
            FloatArray(pixels.size) { i ->
                val color = pixels[i]
                val r = (color shr 16) and 0xFF
                val g = (color shr 8) and 0xFF
                val b = color and 0xFF
                0.299f * r + 0.587f * g + 0.114f * b
            }

        // Apply 3x3 Laplacian operator filter
        var sum = 0.0
        var sqSum = 0.0
        var count = 0

        for (y in 1 until scaledHeight - 1) {
            for (x in 1 until scaledWidth - 1) {
                val idx = y * scaledWidth + x
                val laplacian = (
                    -4 * grays[idx] +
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
