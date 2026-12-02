package com.company.pos.ai

import android.graphics.Bitmap
import android.graphics.Color
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class FrameStatisticsTest {
    private fun stats(vararg luma: Int) = FrameStatistics.of(luma)

    @Test
    fun `mean and spread of a known sample`() {
        val sample = stats(0, 100, 0, 100)

        assertEquals(50f, sample.mean, 0.001f)
        assertEquals(50f, sample.spread, 0.001f)
    }

    @Test
    fun `a black frame, a flat grey frame and an empty sample are blank`() {
        assertTrue(FrameStatistics.of(IntArray(192)).isBlank)
        assertTrue(FrameStatistics.of(IntArray(192) { 128 }).isBlank)
        assertTrue(FrameStatistics.of(IntArray(0)).isBlank)
    }

    @Test
    fun `a very dark frame with a little noise is blank`() {
        assertTrue(FrameStatistics.of(IntArray(192) { if (it % 2 == 0) 3 else 8 }).isBlank)
    }

    @Test
    fun `a plain wall or a dim room is not blank`() {
        assertFalse(FrameStatistics.of(IntArray(192) { 100 + it / 6 }).isBlank)
        assertFalse(FrameStatistics.of(IntArray(192) { if (it % 2 == 0) 10 else 25 }).isBlank)
        assertFalse(FrameStatistics.of(IntArray(192) { if (it % 2 == 0) 2 else 18 }).isBlank)
    }

    @Test
    fun `a scene with texture is not blank`() {
        assertFalse(FrameStatistics.of(IntArray(192) { if (it % 2 == 0) 40 else 200 }).isBlank)
    }

    @Test
    fun `a black bitmap is blank and a half white half black one is not`() {
        val black = Bitmap.createBitmap(64, 48, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.BLACK) }
        val split =
            Bitmap.createBitmap(64, 48, Bitmap.Config.ARGB_8888).apply {
                eraseColor(Color.BLACK)

                for (x in 0 until width / 2) for (y in 0 until height) setPixel(x, y, Color.WHITE)
            }

        assertTrue(FrameStatistics.sample(black).isBlank)
        assertFalse(FrameStatistics.sample(split).isBlank)
    }
}
