package com.company.pos.ui.payment

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import org.junit.Assert.assertEquals
import org.junit.Test

class FaceGeometryTest {

    private val frame = FrameSpec(width = 480, height = 640, mirrored = false)
    private val view = Size(360f, 720f)
    private val box = FaceBox(left = 100f, top = 100f, right = 200f, bottom = 300f)

    @Test
    fun `fill center crop without mirror`() {
        val r = box.toView(frame, view)
        assertEquals(22.5f, r.left, 0.01f)
        assertEquals(135f, r.right, 0.01f)
        assertEquals(112.5f, r.top, 0.01f)
        assertEquals(337.5f, r.bottom, 0.01f)
    }

    @Test
    fun `mirror flips horizontally`() {
        val r = box.toView(frame.copy(mirrored = true), view)
        assertEquals(225f, r.left, 0.01f)
        assertEquals(337.5f, r.right, 0.01f)
        assertEquals(112.5f, r.top, 0.01f)
    }

    @Test
    fun `empty frame gives zero rect`() {
        val r = box.toView(FrameSpec(0, 0, false), view)
        assertEquals(Rect.Zero, r)
    }
}