package com.company.pos.ai

import android.os.SystemClock
import androidx.camera.core.ExperimentalGetImage
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy

/**
 * CameraX ImageAnalysis analyzer optimized for Edge AI on low-spec POS hardware
 * (e.g. 4-core ARM Cortex-A53, 1GB RAM).
 *
 * Implements frame skipping and strict timestamp throttling to maintain UI fluidity (60 FPS)
 * while delegating heavy ONNX/TFLite inference off the main thread.
 */
class FrameAnalyzer(
    private val frameIntervalMs: Long = 150L, // Process 1 frame every ~150ms (~6.6 FPS inference rate)
    private val onFrameAvailable: (imageProxy: ImageProxy) -> Unit
) : ImageAnalysis.Analyzer {

    private var lastAnalyzedTimestamp = 0L

    @ExperimentalGetImage
    override fun analyze(image: ImageProxy) {
        val currentTimestamp = SystemClock.elapsedRealtime()

        // Throttling frame rate to conserve CPU and prevent thermal throttling / memory pressure
        if (currentTimestamp - lastAnalyzedTimestamp < frameIntervalMs) {
            image.close()
            return
        }

        lastAnalyzedTimestamp = currentTimestamp

        try {
            onFrameAvailable(image)
        } finally {
            // Note: If onFrameAvailable delegates asynchronously, the caller MUST call image.close()
            // Otherwise, close immediately here to prevent CameraX buffer exhaustion.
            image.close()
        }
    }
}
