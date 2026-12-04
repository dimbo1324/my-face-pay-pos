package com.company.pos.utils

import androidx.camera.core.ImageProxy
import io.mockk.mockk
import io.mockk.verify
import org.junit.Test

class CloseOnceImageProxyTest {
    private val inner = mockk<ImageProxy>(relaxed = true)

    @Test
    fun `the first close releases the camera frame`() {
        CloseOnceImageProxy(inner).close()

        verify(exactly = 1) { inner.close() }
    }

    @Test
    fun `an early close followed by the caller's close releases the frame once`() {
        val frame = CloseOnceImageProxy(inner)

        frame.close()
        frame.close()
        frame.close()

        verify(exactly = 1) { inner.close() }
    }

    @Test
    fun `a frame never closed is not released behind the caller's back`() {
        CloseOnceImageProxy(inner)

        verify(exactly = 0) { inner.close() }
    }
}
