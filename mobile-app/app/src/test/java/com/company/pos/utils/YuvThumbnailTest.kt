package com.company.pos.utils

import java.nio.ByteBuffer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class YuvThumbnailTest {
    private val frameWidth = 8
    private val frameHeight = 6
    private val thumbWidth = frameWidth / 2
    private val thumbHeight = frameHeight / 2

    private fun lumaAt(
        tx: Int,
        ty: Int,
    ) = 16 + 10 * tx + 40 * ty

    private fun blueAt(
        tx: Int,
        ty: Int,
    ) = 100 + 7 * tx + 3 * ty

    private fun redAt(
        tx: Int,
        ty: Int,
    ) = 150 - 5 * tx + 9 * ty

    private fun frame(
        yRowStride: Int = frameWidth,
        uvPixelStride: Int = 1,
        uvRowStride: Int = thumbWidth * uvPixelStride,
    ): YuvPlanes {
        val y = ByteArray(yRowStride * frameHeight) { 0x55 }
        val u = ByteArray(uvRowStride * thumbHeight + uvPixelStride) { 0x55 }
        val v = ByteArray(uvRowStride * thumbHeight + uvPixelStride) { 0x55 }

        for (row in 0 until frameHeight) {
            for (column in 0 until frameWidth) {
                y[row * yRowStride + column] = lumaAt(column / 2, row / 2).toByte()
            }
        }

        for (ty in 0 until thumbHeight) {
            for (tx in 0 until thumbWidth) {
                u[ty * uvRowStride + tx * uvPixelStride] = blueAt(tx, ty).toByte()
                v[ty * uvRowStride + tx * uvPixelStride] = redAt(tx, ty).toByte()
            }
        }

        return YuvPlanes(
            width = frameWidth,
            height = frameHeight,
            y = ByteBuffer.wrap(y),
            yRowStride = yRowStride,
            u = ByteBuffer.wrap(u),
            v = ByteBuffer.wrap(v),
            uvRowStride = uvRowStride,
            uvPixelStride = uvPixelStride,
        )
    }

    private fun expected(
        tx: Int,
        ty: Int,
    ) = YuvConverter.argbOf(lumaAt(tx, ty).toByte(), blueAt(tx, ty).toByte(), redAt(tx, ty).toByte())

    private fun check(
        rotation: Int,
        mirror: Boolean,
        planes: YuvPlanes = frame(),
    ) {
        val (width, height) = YuvThumbnail.sizeOf(frameWidth, frameHeight, rotation)
        val out = IntArray(width * height)

        assertEquals(width to height, YuvThumbnail.toArgb(planes, rotation, mirror, out))

        for (ty in 0 until thumbHeight) {
            for (tx in 0 until thumbWidth) {
                val (x, y) =
                    when ((rotation + 360) % 360) {
                        90 -> (thumbHeight - 1 - ty) to tx
                        180 -> (thumbWidth - 1 - tx) to (thumbHeight - 1 - ty)
                        270 -> ty to (thumbWidth - 1 - tx)
                        else -> tx to ty
                    }
                val shownX = if (mirror) width - 1 - x else x

                assertEquals("r=$rotation m=$mirror at ($tx,$ty)", expected(tx, ty), out[y * width + shownX])
            }
        }
    }

    @Test
    fun `an upright frame is halved without moving anything`() = check(rotation = 0, mirror = false)

    @Test
    fun `a quarter turn puts the left edge on top`() = check(rotation = 90, mirror = false)

    @Test
    fun `a half turn reverses both axes`() = check(rotation = 180, mirror = false)

    @Test
    fun `three quarters turn puts the right edge on top`() = check(rotation = 270, mirror = false)

    @Test
    fun `a negative rotation counts as its positive equivalent`() = check(rotation = -90, mirror = false)

    @Test
    fun `the front lens is mirrored after the rotation`() {
        check(rotation = 0, mirror = true)
        check(rotation = 90, mirror = true)
        check(rotation = 180, mirror = true)
        check(rotation = 270, mirror = true)
    }

    @Test
    fun `row padding and interleaved chroma are honoured`() =
        check(
            rotation = 270,
            mirror = true,
            planes = frame(yRowStride = 12, uvPixelStride = 2, uvRowStride = 10),
        )

    @Test
    fun `a rotated frame swaps the picture size`() {
        assertEquals(thumbWidth to thumbHeight, YuvThumbnail.sizeOf(frameWidth, frameHeight, 0))
        assertEquals(thumbHeight to thumbWidth, YuvThumbnail.sizeOf(frameWidth, frameHeight, 90))
    }

    @Test
    fun `a rotation that is not a quarter turn is refused`() {
        assertThrows(IllegalArgumentException::class.java) {
            YuvThumbnail.toArgb(frame(), 45, false, IntArray(thumbWidth * thumbHeight))
        }
    }

    @Test
    fun `an output buffer that is too small is refused`() {
        assertThrows(IllegalArgumentException::class.java) {
            YuvThumbnail.toArgb(frame(), 0, false, IntArray(thumbWidth * thumbHeight - 1))
        }
    }

    @Test
    fun `a frame too small for a thumbnail is refused`() {
        val tiny =
            YuvPlanes(1, 1, ByteBuffer.allocate(1), 1, ByteBuffer.allocate(1), ByteBuffer.allocate(1), 1, 1)

        assertThrows(IllegalArgumentException::class.java) { YuvThumbnail.toArgb(tiny, 0, false, IntArray(1)) }
    }
}
