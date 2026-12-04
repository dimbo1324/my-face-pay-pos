package com.company.pos.data.printer

import org.junit.Assert.assertEquals
import org.junit.Test

class LineFitterTest {
    private val fitter = LineFitter(width = 10f) { it.length.toFloat() }

    @Test
    fun `words are kept together up to the width`() {
        assertEquals(listOf("not a", "payment", "document"), fitter.wrap("not a payment document"))
        assertEquals(listOf("short"), fitter.wrap("short"))
    }

    @Test
    fun `a word wider than the paper stays whole and an empty line stays one line`() {
        assertEquals(listOf("abcdefghijklmno"), fitter.wrap("abcdefghijklmno"))
        assertEquals(listOf(""), fitter.wrap(""))
    }

    @Test
    fun `a centred line starts with half the free room in spaces`() {
        assertEquals("   DEMO", fitter.center("DEMO"))
        assertEquals("abcdefghijk", fitter.center("abcdefghijk"))
    }
}
