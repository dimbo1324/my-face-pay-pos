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
    private val frameIntervalMs: Long = 150L,
    private val onFrameAvailable: (imageProxy: ImageProxy) -> Unit,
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

        // Hand over to the ViewModel/Pipeline.
        // RESPONSIBILITY OF CLOSING IS DELEGATED TO THE CALLER!
        onFrameAvailable(image)
    }
}
