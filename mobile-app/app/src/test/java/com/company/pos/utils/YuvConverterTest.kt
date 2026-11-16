package com.company.pos.utils

import java.nio.ByteBuffer
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class YuvConverterTest {
    private val garbage: Byte = 0x55

    /** A frame whose samples are given by functions, laid out with the strides under test. */
    private fun frame(
        width: Int,
        height: Int,
        yRowStride: Int = width,
        uvRowStride: Int = (width + 1) / 2,
        uvPixelStride: Int = 1,
        luma: (Int, Int) -> Int,
        blue: (Int, Int) -> Int = { _, _ -> 128 },
        red: (Int, Int) -> Int = { _, _ -> 128 },
    ): YuvPlanes {
        val y = ByteArray(yRowStride * height) { garbage }
        val u = ByteArray(uvRowStride * ((height + 1) / 2)) { garbage }
        val v = ByteArray(uvRowStride * ((height + 1) / 2)) { garbage }

        for (row in 0 until height) {
            for (column in 0 until width) {
                y[row * yRowStride + column] = luma(column, row).toByte()
            }
        }

        for (row in 0 until (height + 1) / 2) {
            for (column in 0 until (width + 1) / 2) {
                u[row * uvRowStride + column * uvPixelStride] = blue(column, row).toByte()
                v[row * uvRowStride + column * uvPixelStride] = red(column, row).toByte()
            }
        }

        return YuvPlanes(
            width,
            height,
            ByteBuffer.wrap(y),
            yRowStride,
            ByteBuffer.wrap(u),
            ByteBuffer.wrap(v),
            uvRowStride,
            uvPixelStride,
        )
    }

    private fun convert(
        planes: YuvPlanes,
        rotation: Int = 0,
    ): IntArray {
        val out = IntArray(planes.width * planes.height)

        YuvConverter.toArgb(planes, rotation, out)

        return out
    }

    private fun red(pixel: Int) = (pixel shr 16) and 0xFF

    private fun green(pixel: Int) = (pixel shr 8) and 0xFF

    private fun blue(pixel: Int) = pixel and 0xFF

    private fun closeTo(
        expected: Int,
        actual: Int,
        tolerance: Int = 3,
    ) = abs(expected - actual) <= tolerance

    @Test
    fun `limited range white and black come out as white and black`() {
        val white = convert(frame(2, 2, luma = { _, _ -> 235 }))
        val black = convert(frame(2, 2, luma = { _, _ -> 16 }))

        assertTrue(white.all { closeTo(255, red(it)) && closeTo(255, green(it)) && closeTo(255, blue(it)) })
        assertTrue(black.all { closeTo(0, red(it)) && closeTo(0, green(it)) && closeTo(0, blue(it)) })
        assertTrue((white + black).all { (it ushr 24) == 0xFF })
    }

    @Test
    fun `a strongly red chroma gives a red pixel`() {
        val pixel = convert(frame(2, 2, luma = { _, _ -> 81 }, blue = { _, _ -> 90 }, red = { _, _ -> 240 })).first()

        assertTrue(red(pixel) > 240)
        assertTrue(green(pixel) < 25)
        assertTrue(blue(pixel) < 25)
    }

    @Test
    fun `a row stride wider than the picture gives the same picture as a tight one`() {
        val luma = { x: Int, y: Int -> 16 + (x * 7 + y * 13) % 200 }
        val chroma = { x: Int, y: Int -> 64 + (x * 11 + y * 5) % 120 }
        val tight = convert(frame(16, 8, luma = luma, blue = chroma, red = { x, y -> 255 - chroma(x, y) }))
        val padded =
            convert(
                frame(
                    16,
                    8,
                    yRowStride = 64,
                    uvRowStride = 64,
                    luma = luma,
                    blue = chroma,
                    red = { x, y -> 255 - chroma(x, y) },
                ),
            )

        assertEquals(tight.toList(), padded.toList())
    }

    @Test
    fun `interleaved chroma gives the same picture as planar chroma`() {
        val luma = { x: Int, y: Int -> 30 + (x * 5 + y * 9) % 180 }
        val chroma = { x: Int, y: Int -> 70 + (x * 3 + y * 7) % 110 }
        val planar = convert(frame(8, 8, luma = luma, blue = chroma, red = chroma))
        val interleaved =
            convert(frame(8, 8, uvRowStride = 8, uvPixelStride = 2, luma = luma, blue = chroma, red = chroma))

        assertEquals(planar.toList(), interleaved.toList())
    }

    @Test
    fun `each quarter turn puts a pixel where a clockwise turn would`() {
        // 4 wide, 2 high; every pixel has its own luma.
        val planes = frame(4, 2, luma = { x, y -> 16 + 20 * (y * 4 + x) })
        val upright = convert(planes)

        fun at(
            picture: IntArray,
            width: Int,
            x: Int,
            y: Int,
        ) = picture[y * width + x]

        val quarter = convert(planes, 90)
        val half = convert(planes, 180)
        val threeQuarters = convert(planes, 270)

        // The top-left pixel moves to the top-right after a clockwise quarter turn, to the
        // bottom-right after a half turn and to the bottom-left after three quarters.
        assertEquals(at(upright, 4, 0, 0), at(quarter, 2, 1, 0))
        assertEquals(at(upright, 4, 3, 0), at(quarter, 2, 1, 3))
        assertEquals(at(upright, 4, 0, 1), at(quarter, 2, 0, 0))
        assertEquals(at(upright, 4, 0, 0), at(half, 4, 3, 1))
        assertEquals(at(upright, 4, 3, 1), at(half, 4, 0, 0))
        assertEquals(at(upright, 4, 0, 0), at(threeQuarters, 2, 0, 3))
        assertEquals(at(upright, 4, 3, 0), at(threeQuarters, 2, 0, 0))
    }

    @Test
    fun `a quarter turn swaps the size and the others keep it`() {
        assertEquals(480 to 640, YuvConverter.rotatedSize(640, 480, 90))
        assertEquals(480 to 640, YuvConverter.rotatedSize(640, 480, 270))
        assertEquals(480 to 640, YuvConverter.rotatedSize(640, 480, -90))
        assertEquals(640 to 480, YuvConverter.rotatedSize(640, 480, 0))
        assertEquals(640 to 480, YuvConverter.rotatedSize(640, 480, 180))
        assertEquals(640 to 480, YuvConverter.rotatedSize(640, 480, 360))
    }

    @Test
    fun `a rotation that is not a quarter turn, a short buffer or a short stride are refused`() {
        val planes = frame(4, 4, luma = { _, _ -> 100 })

        assertThrows(IllegalArgumentException::class.java) { YuvConverter.toArgb(planes, 45, IntArray(16)) }
        assertThrows(IllegalArgumentException::class.java) { YuvConverter.toArgb(planes, 0, IntArray(15)) }
        assertThrows(IllegalArgumentException::class.java) {
            YuvPlanes(8, 2, ByteBuffer.allocate(16), 4, ByteBuffer.allocate(8), ByteBuffer.allocate(8), 4, 1)
        }
    }

    @Test
    fun `the buffer of a pipeline is reused until the frame grows`() {
        val buffers = FrameBuffers()
        val first = buffers.argb(100)

        assertTrue(buffers.argb(50) === first)
        assertTrue(buffers.argb(100) === first)
        assertTrue(buffers.argb(101).size >= 101)
    }
}
