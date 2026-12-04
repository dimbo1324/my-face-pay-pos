package com.company.pos.ai

import android.os.SystemClock
import androidx.camera.core.ExperimentalGetImage
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy

/**
 * Hands camera frames to the pipeline, at most one every [frameIntervalMs]. The real pace is set
 * by the pipeline: the camera keeps only the latest frame (`STRATEGY_KEEP_ONLY_LATEST`) and the
 * next one arrives when the previous was closed, so a slow device analyses fewer frames by
 * itself. The floor keeps a fast device from heating up for frames nobody needs: 10 a second
 * are enough to see a face settle and a smile start.
 */
class FrameAnalyzer(
    private val frameIntervalMs: Long = MIN_FRAME_INTERVAL_MS,
    private val cadence: DeliveryCadence = DeliveryCadence(),
    private val onFrameAvailable: (imageProxy: ImageProxy) -> Unit,
) : ImageAnalysis.Analyzer {
    private var lastAnalyzedTimestamp = 0L

    @ExperimentalGetImage
    override fun analyze(image: ImageProxy) {
        val currentTimestamp = SystemClock.elapsedRealtime()

        if (currentTimestamp - lastAnalyzedTimestamp < frameIntervalMs) {
            image.close()
            cadence.onDelivered(handOn = false)
            return
        }

        lastAnalyzedTimestamp = currentTimestamp
        cadence.onDelivered(handOn = true)

        // The receiver closes the frame when it is done with it.
        onFrameAvailable(image)
    }

    companion object {
        /** The shortest time between two analysed frames. */
        const val MIN_FRAME_INTERVAL_MS = 100L
    }
}
