package com.company.pos.ai

import android.content.Context
import androidx.camera.core.ImageProxy
import com.company.pos.ai.bestshot.BestShotSelector
import com.company.pos.ai.detector.FaceDetector
import com.company.pos.ai.liveness.LivenessDetector
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.QualityScores
import com.company.pos.utils.ImageUtils
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import timber.log.Timber

sealed interface PipelineResult {
    data object NoFaceDetected : PipelineResult

    data class FaceDetected(
        val boundingBox: FaceBoundingBox,
        val frameWidth: Int,
        val frameHeight: Int,
    ) : PipelineResult

    /** The best shot, ready to send: the aligned crop with its quality scores and liveness hint. */
    data class Completed(
        val capture: FaceCapture,
    ) : PipelineResult
}

/** Turns camera frames into biometric results; the seam that lets the UI be tested. */
interface FaceFrameProcessor {
    fun startNewTransaction()

    suspend fun processFrame(imageProxy: ImageProxy): PipelineResult

    fun release()
}

/**
 * On-device pipeline: face detection -> best shot -> aligned 112x112 crop -> liveness hint.
 * There is no embedding here: the server computes the only authoritative one. Heavy inference
 * runs on Dispatchers.Default, never on the main thread.
 */
class BiometricPipeline(
    context: Context,
) : FaceFrameProcessor {
    private val detector = FaceDetector(context)
    private val bestShotSelector = BestShotSelector()
    private val livenessDetector = LivenessDetector(context)

    override fun startNewTransaction() {
        bestShotSelector.startNewSession()
    }

    /**
     * Processes an incoming camera frame asynchronously off the main UI thread.
     */
    override suspend fun processFrame(imageProxy: ImageProxy): PipelineResult =
        withContext(Dispatchers.Default) {
            val bitmap =
                ImageUtils.imageProxyToBitmap(imageProxy)
                    ?: return@withContext PipelineResult.NoFaceDetected

            val faces = detector.detectFaces(bitmap)
            if (faces.isEmpty()) {
                bitmap.recycle() // Prevent OOM
                return@withContext PipelineResult.NoFaceDetected
            }

            val primaryFace = faces.first()
            val frameWidth = bitmap.width
            val frameHeight = bitmap.height

            val bestShot =
                bestShotSelector.offerFrame(
                    frameBitmap = bitmap,
                    face = primaryFace,
                    frameWidth = frameWidth,
                    frameHeight = frameHeight,
                )

            bitmap.recycle() // Original bitmap no longer needed, BestShot selector copies crop if valid

            if (bestShot == null) {
                return@withContext PipelineResult.FaceDetected(primaryFace, frameWidth, frameHeight)
            }

            try {
                val liveness = livenessDetector.readHint(bestShot.faceBitmap)
                val quality =
                    QualityScores(
                        faceConfidence = bestShot.boundingBox.score.coerceIn(0f, 1f),
                        sharpness = bestShot.quality.sharpnessScore.coerceAtLeast(0f),
                        faceWidthRatio = (bestShot.boundingBox.rect.width() / frameWidth).coerceIn(0f, 1f),
                    )

                Timber.i("best shot ready: liveness_hint=%s", liveness.verdict)

                PipelineResult.Completed(FaceCapture(ImageUtils.toRgb24(bestShot.faceBitmap), quality, liveness))
            } finally {
                bestShot.faceBitmap.recycle()
            }
        }

    override fun release() {
        detector.release()
        bestShotSelector.reset()
        livenessDetector.release()
    }
}
