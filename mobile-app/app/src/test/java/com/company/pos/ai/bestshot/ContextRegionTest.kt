package com.company.pos.ai.bestshot

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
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
    fun `a face without area or a frame too small has no region`() {
        assertNull(ContextRegion.around(10f, 10f, 8f, 40f, 640, 480))
        assertNull(ContextRegion.around(0f, 0f, 0f, 0f, 1, 1))
    }

    @Test
    fun `the region is scaled down to 320 pixels at most and never enlarged`() {
        assertEquals(320 to 320, ContextRegion(0, 0, 400, 400).outputSize())
        assertEquals(320 to 240, ContextRegion(0, 0, 399, 299).outputSize())
        assertEquals(200 to 100, ContextRegion(0, 0, 199, 99).outputSize())
    }
}
