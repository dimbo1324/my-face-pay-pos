package com.company.pos.data.device

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FrameRatePolicyTest {
    private val policy = FrameRatePolicy()

    @Test
    fun `the front NEW9220 gets 15 to 30`() {
        val offered = listOf(5 to 15, 15 to 15, 5 to 20, 20 to 20, 5 to 30, 15 to 30, 20 to 30, 30 to 30)

        assertEquals(15 to 30, policy.choose(offered))
    }

    @Test
    fun `the back NEW9220 gets 20 to 30`() {
        val offered = listOf(5 to 15, 15 to 15, 5 to 20, 20 to 20, 5 to 24, 24 to 24, 5 to 30, 20 to 30, 30 to 30)

        assertEquals(20 to 30, policy.choose(offered))
    }

    @Test
    fun `no ranges means nothing is set`() {
        assertNull(policy.choose(emptyList()))
    }

    @Test
    fun `a single range is taken as it is`() {
        assertEquals(30 to 30, policy.choose(listOf(30 to 30)))
        assertEquals(5 to 10, policy.choose(listOf(5 to 10)))
    }

    @Test
    fun `without a floor of 15 the largest lower bound wins`() {
        assertEquals(10 to 12, policy.choose(listOf(5 to 12, 10 to 12, 7 to 12)))
    }

    @Test
    fun `slower ranges never win over a faster one`() {
        assertEquals(24 to 60, policy.choose(listOf(30 to 30, 24 to 60, 15 to 15)))
    }
}
