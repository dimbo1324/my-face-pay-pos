package com.company.pos.ui.payment

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import com.company.pos.ui.payment.components.HeadOval
import com.company.pos.ui.payment.components.HeadOvalTracker
import com.company.pos.ui.payment.components.ScanGeometry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class HeadOvalTest {
    private val canvas = Size(720f, 1184f)
    private val free = Rect(0f, 200f, 720f, 1080f)
    private val margin = 60f
    private val full = ScanGeometry.oval(free, canvas, expansion = 1f, margin = margin)
    private val bounds = ScanGeometry.bounds(free, canvas, margin)

    @Test
    fun `the head is the face box grown for the ears, the hair and the chin`() {
        val head = HeadOval.head(Rect(100f, 200f, 300f, 400f))

        assertEquals(70f, head.left, 0.01f)
        assertEquals(330f, head.right, 0.01f)
        assertEquals(200f - 200f * HeadOval.TOP_GROWTH, head.top, 0.01f)
        assertEquals(400f + 200f * HeadOval.BOTTOM_GROWTH, head.bottom, 0.01f)
    }

    @Test
    fun `the bounds are the free area on the screen less the margin`() {
        assertEquals(Rect(60f, 260f, 660f, 1020f), bounds)
        assertTrue(holds(bounds, full))
    }

    @Test
    fun `a head of ordinary size gets an oval of the scanner's shape that holds it`() {
        val head = HeadOval.head(Rect(230f, 420f, 490f, 730f))
        val oval = HeadOval.fit(head, full, bounds)

        assertTrue(oval.height > full.height * HeadOval.MIN_SHARE && oval.height < full.height)
        assertEquals(ScanGeometry.ASPECT, oval.width / oval.height, 0.001f)
        assertTrue("oval $oval must hold head $head", holds(oval, head))
        assertEquals(head.center.x, oval.center.x, 0.01f)
        assertEquals(head.center.y, oval.center.y, 0.01f)
    }

    @Test
    fun `a far face still gets a visible oval and a near one no more than the full oval`() {
        val far = HeadOval.fit(HeadOval.head(Rect(340f, 600f, 380f, 650f)), full, bounds)
        val near = HeadOval.fit(HeadOval.head(Rect(-200f, 100f, 900f, 1300f)), full, bounds)

        assertEquals(full.height * HeadOval.MIN_SHARE, far.height, 0.01f)
        assertEquals(full.height, near.height, 0.01f)
        assertEquals(full.width, near.width, 0.01f)
    }

    @Test
    fun `a face at the edge of the frame keeps the oval inside the free area`() {
        listOf(
            Rect(0f, 0f, 150f, 180f),
            Rect(600f, 0f, 720f, 150f),
            Rect(0f, 1000f, 160f, 1184f),
            Rect(620f, 1050f, 720f, 1184f),
        ).forEach { face ->
            val oval = HeadOval.fit(HeadOval.head(face), full, bounds)

            assertTrue("$oval outside $bounds", oval.left >= bounds.left - 0.01f && oval.right <= bounds.right + 0.01f)
            assertTrue("$oval outside $bounds", oval.top >= bounds.top - 0.01f && oval.bottom <= bounds.bottom + 0.01f)
        }
    }

    @Test
    fun `an empty full oval stays empty`() {
        val empty = ScanGeometry.oval(Rect(0f, 600f, 720f, 610f), canvas, 1f, margin)

        assertTrue(
            HeadOval
                .fit(
                    Rect(0f, 0f, 100f, 100f),
                    empty,
                    ScanGeometry.bounds(Rect(0f, 600f, 720f, 610f), canvas, margin),
                ).isEmpty,
        )
    }

    @Test
    fun `small moves are ignored, real ones are followed`() {
        val shown = Rect(100f, 100f, 400f, 500f)
        val nudge = shown.translate(400f * HeadOval.DEAD_BAND * 0.5f, 0f)
        val step = shown.translate(0f, 400f * HeadOval.DEAD_BAND * 2f)
        val grown = Rect(90f, 90f, 410f, 530f)

        assertSame(shown, HeadOval.settle(shown, nudge))
        assertEquals(step, HeadOval.settle(shown, step))
        assertEquals(grown, HeadOval.settle(shown, grown))
        assertEquals(nudge, HeadOval.settle(null, nudge))
    }

    @Test
    fun `the tracker follows one capture and keeps its place without a face`() {
        val tracker = HeadOvalTracker()
        val face = Rect(260f, 460f, 460f, 700f)

        assertNull(tracker.update(null, full, bounds))

        val first = tracker.update(face, full, bounds)

        assertNotNull(first)
        assertNear(first!!, tracker.update(null, full, bounds))
        assertNear(first, tracker.update(face.translate(2f, 2f), full, bounds))

        tracker.reset()

        assertNull(tracker.update(null, full, bounds))
    }

    @Test
    fun `a kept oval is refitted when the free area shrinks`() {
        val tracker = HeadOvalTracker()

        tracker.update(Rect(-200f, 100f, 900f, 1300f), full, bounds)

        val smallFree = Rect(0f, 400f, 720f, 900f)
        val smallFull = ScanGeometry.oval(smallFree, canvas, 1f, margin)
        val smallBounds = ScanGeometry.bounds(smallFree, canvas, margin)
        val kept = tracker.update(null, smallFull, smallBounds)

        assertNotNull(kept)
        assertEquals(smallFull.height, kept!!.height, 0.01f)
        assertTrue(kept.top >= smallBounds.top - 0.01f && kept.bottom <= smallBounds.bottom + 0.01f)
    }

    private fun holds(
        outer: Rect,
        inner: Rect,
    ): Boolean =
        outer.left <= inner.left + EPSILON &&
            outer.top <= inner.top + EPSILON &&
            outer.right >= inner.right - EPSILON &&
            outer.bottom >= inner.bottom - EPSILON

    private fun assertNear(
        expected: Rect,
        actual: Rect?,
    ) {
        assertNotNull(actual)
        assertTrue("$actual is not $expected", holds(expected, actual!!) && holds(actual, expected))
    }

    @Test
    fun `nothing is followed while the screen has no room`() {
        val tracker = HeadOvalTracker()
        val noRoom = Rect(0f, 600f, 720f, 610f)

        assertNull(
            tracker.update(
                Rect(260f, 460f, 460f, 700f),
                ScanGeometry.oval(noRoom, canvas, 1f, margin),
                ScanGeometry.bounds(noRoom, canvas, margin),
            ),
        )
    }

    private companion object {
        const val EPSILON = 0.01f
    }
}
