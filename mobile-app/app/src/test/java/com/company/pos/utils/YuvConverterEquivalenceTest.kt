package com.company.pos.utils

import java.nio.ByteBuffer
import kotlin.random.Random
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The fast conversion must give exactly what the straightforward one gave: the reference below
 * is the previous implementation, pixel by pixel with absolute buffer reads.
 */
class YuvConverterEquivalenceTest {
    private val random = Random(20261122)

    private fun reference(
        planes: YuvPlanes,
        rotation: Int,
    ): IntArray {
        val width = planes.width
        val height = planes.height
        val (outWidth, _) = YuvConverter.rotatedSize(width, height, rotation)
        val out = IntArray(width * height)

        for (row in 0 until height) {
            for (column in 0 until width) {
                val luma = (planes.y.get(row * planes.yRowStride + column).toInt() and 0xFF) - 16
                val chroma = (row shr 1) * planes.uvRowStride + (column shr 1) * planes.uvPixelStride
                val u = (planes.u.get(chroma).toInt() and 0xFF) - 128
                val v = (planes.v.get(chroma).toInt() and 0xFF) - 128
                val scaled = 1192 * luma.coerceAtLeast(0)
                val red = ((scaled + 1634 * v) shr 10).coerceIn(0, 255)
                val green = ((scaled - 400 * u - 833 * v) shr 10).coerceIn(0, 255)
                val blue = ((scaled + 2066 * u) shr 10).coerceIn(0, 255)
                val destination =
                    when (rotation) {
                        90 -> column * outWidth + (height - 1 - row)
                        180 -> (height - 1 - row) * outWidth + (width - 1 - column)
                        270 -> (width - 1 - column) * outWidth + row
                        else -> row * outWidth + column
                    }

                out[destination] = (0xFF shl 24) or (red shl 16) or (green shl 8) or blue
            }
        }

        return out
    }

    private fun bytes(size: Int) = ByteArray(size).also { random.nextBytes(it) }

    /** A planar frame with padded rows; the buffers' positions are moved on purpose. */
    private fun planar(
        width: Int,
        height: Int,
        padding: Int,
    ): YuvPlanes {
        val yStride = width + padding
        val uvStride = (width + 1) / 2 + padding
        val uvRows = (height + 1) / 2

        return YuvPlanes(
            width = width,
            height = height,
            y = ByteBuffer.wrap(bytes(yStride * height)).also { it.position(minOf(3, it.limit())) },
            yRowStride = yStride,
            u = ByteBuffer.wrap(bytes(uvStride * uvRows)),
            v = ByteBuffer.wrap(bytes(uvStride * uvRows)).also { it.position(1) },
            uvRowStride = uvStride,
            uvPixelStride = 1,
        )
    }

    /** A semi-planar (NV12-like) frame: U and V are views of one interleaved plane. */
    private fun semiPlanar(
        width: Int,
        height: Int,
    ): YuvPlanes {
        val uvStride = ((width + 1) / 2) * 2
        val uvRows = (height + 1) / 2
        val interleaved = bytes(uvStride * uvRows)
        val u = ByteBuffer.wrap(interleaved, 0, interleaved.size - 1).slice()
        val v = ByteBuffer.wrap(interleaved, 1, interleaved.size - 1).slice()

        return YuvPlanes(
            width = width,
            height = height,
            y = ByteBuffer.wrap(bytes(width * height)),
            yRowStride = width,
            u = u,
            v = v,
            uvRowStride = uvStride,
            uvPixelStride = 2,
        )
    }

    @Test
    fun `every rotation, odd sizes, padded rows and interleaved chroma convert exactly as before`() {
        val frames =
            listOf(
                planar(64, 48, padding = 0),
                planar(37, 23, padding = 5),
                planar(1, 1, padding = 0),
                semiPlanar(40, 30),
                semiPlanar(33, 17),
            )

        for (frame in frames) {
            for (rotation in listOf(0, 90, 180, 270, -90, 450)) {
                val expected = reference(frame, ((rotation % 360) + 360) % 360)
                val actual = IntArray(frame.width * frame.height)
                val size = YuvConverter.toArgb(frame, rotation, actual)

                assertEquals(YuvConverter.rotatedSize(frame.width, frame.height, rotation), size)
                assertArrayEquals("${frame.width}x${frame.height} rotated $rotation", expected, actual)
            }
        }
    }

    @Test
    fun `a buffer reused for frames of different sizes converts each one correctly`() {
        val large = planar(64, 48, padding = 2)
        val small = planar(16, 8, padding = 0)
        val out = IntArray(64 * 48)

        YuvConverter.toArgb(large, 90, out)
        YuvConverter.toArgb(small, 0, out)

        assertArrayEquals(reference(small, 0), out.copyOf(16 * 8))
    }
}
