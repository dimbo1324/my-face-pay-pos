package com.company.pos.data.device

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class StreamModePolicyTest {
    private val policy = StreamModePolicy()

    @Test
    fun `an unknown camera starts with two streams`() {
        val decision = policy.initial(remembered = false)

        assertEquals(StreamMode.TWO_STREAMS, decision.mode)
        assertEquals(StreamModeReason.DEFAULT, decision.reason)
    }

    @Test
    fun `a remembered camera starts with one stream`() {
        val decision = policy.initial(remembered = true)

        assertEquals(StreamMode.SINGLE_STREAM, decision.mode)
        assertEquals(StreamModeReason.REMEMBERED, decision.reason)
    }

    @Test
    fun `a stall with two streams switches to one`() {
        val decision = policy.onStall(StreamMode.TWO_STREAMS)

        assertNotNull(decision)
        assertEquals(StreamMode.SINGLE_STREAM, decision?.mode)
        assertEquals(StreamModeReason.STALL, decision?.reason)
    }

    @Test
    fun `a stall with one stream changes nothing, so the switch never loops`() {
        assertNull(policy.onStall(StreamMode.SINGLE_STREAM))
    }
}
