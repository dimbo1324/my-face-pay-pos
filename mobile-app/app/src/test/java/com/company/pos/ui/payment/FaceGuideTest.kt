package com.company.pos.ui.payment

import android.graphics.RectF
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.testing.testCapture
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class FaceGuideTest {
    private val guide = FaceGuide(HintStabilizer(framesRequired = 2))

    private fun face(
        left: Float,
        right: Float,
    ) = PipelineResult.FaceDetected(FaceBoundingBox(RectF(left, 100f, right, 400f), 0.9f), 640, 480)

    @Test
    fun `a detected face is tracked where it lies and its hint holds before it shows`() {
        val far = face(300f, 400f)
        val tracking = FaceTracking(FaceBox(300f, 100f, 400f, 400f), FrameSpec(640, 480, mirrored = true))

        assertEquals(FaceGuidance.Align(null, tracking), guide.follow(far, mirrored = true))
        assertEquals(FaceGuidance.Align(FaceHint.MOVE_CLOSER, tracking), guide.follow(far, mirrored = true))
        assertEquals(tracking, FaceGuide.track(far, mirrored = true))
    }

    @Test
    fun `nobody in the frame says so and starts the hint over`() {
        val far = face(300f, 400f)

        guide.follow(far, mirrored = false)
        guide.follow(far, mirrored = false)

        assertEquals(FaceGuidance.NoFace, guide.follow(PipelineResult.NoFaceDetected, mirrored = false))
        assertNull(FaceGuidance.NoFace.face)
        assertNull((guide.follow(far, mirrored = false) as FaceGuidance.Align).hint)
    }

    @Test
    fun `a second person always asks for one person and follows no face`() {
        assertEquals(
            FaceGuidance.Align(FaceHint.ONE_PERSON, face = null),
            guide.follow(PipelineResult.SeveralPeople, mirrored = false),
        )
    }

    @Test
    fun `a best shot is not guided and starts the hint over`() {
        val far = face(300f, 400f)

        guide.follow(far, mirrored = false)
        guide.follow(far, mirrored = false)

        assertNull(guide.follow(PipelineResult.Completed(testCapture()), mirrored = false))
        assertNull((guide.follow(far, mirrored = false) as FaceGuidance.Align).hint)
    }
}
