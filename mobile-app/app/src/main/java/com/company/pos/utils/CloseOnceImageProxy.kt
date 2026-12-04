package com.company.pos.utils

import androidx.camera.core.ForwardingImageProxy
import androidx.camera.core.ImageProxy
import java.util.concurrent.atomic.AtomicBoolean

/**
 * A camera frame that can be released early and again later without harm: the first [close]
 * returns the frame to the camera, every further one does nothing. CameraX counts closes, so a
 * second close of the plain frame would release a buffer someone else still holds. The pipeline
 * closes the frame as soon as it is converted, so the camera can deliver the next one while the
 * face is searched; the caller's own `finally` stays as the guarantee for every other path. After
 * the first close the planes must not be read, nor the size asked.
 */
class CloseOnceImageProxy(
    image: ImageProxy,
) : ForwardingImageProxy(image) {
    private val closed = AtomicBoolean(false)

    override fun close() {
        if (closed.compareAndSet(false, true)) super.close()
    }
}
