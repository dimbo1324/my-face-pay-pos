package com.company.pos.ai.bestshot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ContextRegionTest {
    @Test
    fun `the face box widens four times around its centre, as on the server`() {
        assertEquals(ContextRegion(120, 40, 520, 440), ContextRegion.around(270f, 190f, 369f, 289f, 640, 480))
    }

    @Test
    fun `a region that sticks out is moved inside and a large face shrinks the widening`() {
        assertEquals(ContextRegion(0, 40, 400, 440), ContextRegion.around(0f, 190f, 99f, 289f, 640, 480))
        assertEquals(ContextRegion(0, 0, 199, 199), ContextRegion.around(0f, 0f, 149f, 149f, 200, 200))
    }

    @Test
    fun `a face touching every edge or corner stays within frame bounds`() {
        val corners =
            listOf(
                ContextRegion.around(0f, 0f, 99f, 99f, 640, 480),
                ContextRegion.around(540f, 0f, 639f, 99f, 640, 480),
                ContextRegion.around(0f, 380f, 99f, 479f, 640, 480),
                ContextRegion.around(540f, 380f, 639f, 479f, 640, 480),
                ContextRegion.around(0f, 0f, 639f, 479f, 640, 480),
            )

        corners.forEach { region ->
            assertNotNull(region)
            assertTrue(region!!.left in 0..639)
            assertTrue(region.top in 0..479)
            assertTrue(region.right in region.left..639)
            assertTrue(region.bottom in region.top..479)
        }

        assertEquals(ContextRegion(239, 79, 639, 479), ContextRegion.around(540f, 380f, 639f, 479f, 640, 480))
        assertEquals(ContextRegion(0, 0, 639, 479), ContextRegion.around(0f, 0f, 639f, 479f, 640, 480))
    }

    @Test
    fun `a face larger than the frame is clamped inside the frame`() {
        val region = ContextRegion.around(-50f, -40f, 700f, 520f, 640, 480)

        assertNotNull(region)
        assertTrue(region!!.left >= 0)
        assertTrue(region.top >= 0)
        assertTrue(region.right <= 639)
        assertTrue(region.bottom <= 479)
        assertTrue(region.width > 0 && region.height > 0)
    }

    @Test
    fun `a single pixel face box still produces a valid context region`() {
        val region = ContextRegion.around(100f, 100f, 100f, 100f, 640, 480)

        assertEquals(ContextRegion(8, 8, 12, 12), ContextRegion.around(10f, 10f, 10f, 10f, 640, 480))
        assertNotNull(region)
        assertEquals(5, region!!.width)
        assertEquals(5, region.height)
    }

    @Test
    fun `a face without area or a frame too small has no region`() {
        assertNull(ContextRegion.around(10f, 10f, 8f, 40f, 640, 480))
        assertNull(ContextRegion.around(10f, 40f, 40f, 10f, 640, 480))
        assertNull(ContextRegion.around(0f, 0f, 0f, 0f, 1, 1))
        assertNull(ContextRegion.around(0f, 0f, 10f, 10f, 0, 480))
        assertNull(ContextRegion.around(0f, 0f, 10f, 10f, 640, -1))
    }

    @Test
    fun `the region is scaled down to 320 pixels at most and never enlarged`() {
        assertEquals(320 to 320, ContextRegion(0, 0, 400, 400).outputSize())
        assertEquals(320 to 240, ContextRegion(0, 0, 399, 299).outputSize())
        assertEquals(160 to 320, ContextRegion(0, 0, 199, 399).outputSize())
        assertEquals(320 to 320, ContextRegion(0, 0, 319, 319).outputSize())
        assertEquals(320 to 100, ContextRegion(0, 0, 319, 99).outputSize())
        assertEquals(200 to 100, ContextRegion(0, 0, 199, 99).outputSize())
        assertEquals(320 to 1, ContextRegion(0, 0, 999, 0).outputSize())
        assertEquals(1 to 320, ContextRegion(0, 0, 0, 999).outputSize())
    }
}
