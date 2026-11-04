package com.company.pos.ui.payment

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FaceHintResolverTest {

    private val frame = FrameSpec(width = 480, height = 640, mirrored = true)

    @Test
    fun `small face asks to move closer`() {
        val box = FaceBox(190f, 200f, 290f, 360f)
        assertEquals(FaceHint.MoveCloser, FaceHintResolver.resolve(box, frame))
    }

    @Test
    fun `huge face asks to move back`() {
        val box = FaceBox(40f, 100f, 440f, 500f)
        assertEquals(FaceHint.MoveBack, FaceHintResolver.resolve(box, frame))
    }

    @Test
    fun `good face gives no hint`() {
        val box = FaceBox(120f, 150f, 360f, 450f)
        assertNull(FaceHintResolver.resolve(box, frame))
    }

    @Test
    fun `face on the side asks to center`() {
        val box = FaceBox(0f, 150f, 200f, 450f)
        assertEquals(FaceHint.CenterFace, FaceHintResolver.resolve(box, frame))
    }

    @Test
    fun `stabilizer needs three equal frames`() {
        val s = HintStabilizer(framesRequired = 3)
        assertNull(s.submit(FaceHint.MoveCloser))
        assertNull(s.submit(FaceHint.MoveCloser))
        assertEquals(FaceHint.MoveCloser, s.submit(FaceHint.MoveCloser))
    }
}