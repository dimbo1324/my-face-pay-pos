package com.company.pos.ai

import android.graphics.Bitmap
import com.company.pos.ai.align.FaceAligner
import com.company.pos.ai.align.SimilarityTransform
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class FaceAlignerTest {
    @Test
    fun `the template maps onto itself with the identity`() {
        val transform = SimilarityTransform.estimate(FaceAligner.TEMPLATE, FaceAligner.TEMPLATE)

        assertEquals(1f, transform.a, 1e-4f)
        assertEquals(0f, transform.b, 1e-4f)
        assertEquals(0f, transform.translateX, 1e-3f)
        assertEquals(0f, transform.translateY, 1e-3f)
    }

    @Test
    fun `a scaled and shifted face is mapped back to the template`() {
        val shifted = FloatArray(10) { index -> FaceAligner.TEMPLATE[index] * 2f + if (index % 2 == 0) 10f else 20f }
        val transform = SimilarityTransform.estimate(shifted, FaceAligner.TEMPLATE)

        assertEquals(0.5f, transform.a, 1e-4f)
        assertEquals(0f, transform.b, 1e-4f)
        assertEquals(-5f, transform.translateX, 1e-3f)
        assertEquals(-10f, transform.translateY, 1e-3f)
    }

    @Test
    fun `a rotated face is mapped back to the template`() {
        val rotated =
            FloatArray(10) { index ->
                val x = FaceAligner.TEMPLATE[index / 2 * 2]
                val y = FaceAligner.TEMPLATE[index / 2 * 2 + 1]

                if (index % 2 == 0) -y else x
            }
        val transform = SimilarityTransform.estimate(rotated, FaceAligner.TEMPLATE)
        val values = transform.matrixValues()

        for (point in 0 until 5) {
            val sx = rotated[point * 2]
            val sy = rotated[point * 2 + 1]

            assertEquals(FaceAligner.TEMPLATE[point * 2], values[0] * sx + values[1] * sy + values[2], 1e-2f)
            assertEquals(FaceAligner.TEMPLATE[point * 2 + 1], values[3] * sx + values[4] * sy + values[5], 1e-2f)
        }
    }

    @Test
    fun `coinciding points cannot define a transform`() {
        assertThrows(IllegalArgumentException::class.java) {
            SimilarityTransform.estimate(FloatArray(10), FaceAligner.TEMPLATE)
        }
        assertThrows(IllegalArgumentException::class.java) {
            SimilarityTransform.estimate(FloatArray(2), FloatArray(2))
        }
    }

    @Test
    fun `the aligned crop is 112 by 112`() {
        val frame = Bitmap.createBitmap(200, 200, Bitmap.Config.ARGB_8888)
        val crop = FaceAligner.align(frame, FaceAligner.TEMPLATE)

        assertNotNull(crop)
        assertEquals(FaceAligner.SIDE, crop!!.width)
        assertEquals(FaceAligner.SIDE, crop.height)
    }

    @Test
    fun `wrong or degenerate landmarks give no crop`() {
        val frame = Bitmap.createBitmap(50, 50, Bitmap.Config.ARGB_8888)

        assertNull(FaceAligner.align(frame, FloatArray(4)))
        assertNull(FaceAligner.align(frame, FloatArray(10)))
    }
}
