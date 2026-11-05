package com.company.pos.ai

import android.content.Context
import androidx.camera.core.ImageProxy
import com.company.pos.ai.bestshot.BestShotCandidate
import com.company.pos.ai.bestshot.BestShotSelector
import com.company.pos.ai.detector.FaceDetector
import com.company.pos.ai.embedder.FaceEmbedder
import com.company.pos.ai.liveness.LivenessDetector
import com.company.pos.ai.liveness.LivenessResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.utils.ImageUtils
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

sealed interface PipelineResult {
    data object NoFaceDetected : PipelineResult

    data class FaceDetected(
        val boundingBox: FaceBoundingBox,
        val frameWidth: Int,
        val frameHeight: Int,
    ) : PipelineResult

    data class LivenessFailed(
        val result: LivenessResult,
    ) : PipelineResult

    data class Completed(
        val bestShot: BestShotCandidate,
        val liveness: LivenessResult,
        val embedding: FloatArray,
    ) : PipelineResult
}

/** Turns camera frames into biometric results; the seam that lets the UI be tested. */
interface FaceFrameProcessor {
    fun startNewTransaction()

    suspend fun processFrame(imageProxy: ImageProxy): PipelineResult

    fun release()
}

/**
 * On-device pipeline: face detection -> best shot -> liveness -> embedding. Heavy inference
 * runs on Dispatchers.Default, never on the main thread.
 */
class BiometricPipeline(
    context: Context,
) : FaceFrameProcessor {
    private val detector = FaceDetector(context)
    private val bestShotSelector = BestShotSelector()
    private val livenessDetector = LivenessDetector(context)
    private val embedder = FaceEmbedder(context)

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

            // Offer frame to BestShot selector
            val bestShot =
                bestShotSelector.offerFrame(
                    frameBitmap = bitmap,
                    face = primaryFace,
                    frameWidth = bitmap.width,
                    frameHeight = bitmap.height,
                )

            bitmap.recycle() // Original bitmap no longer needed, BestShot selector copies crop if valid

            if (bestShot == null) {
                return@withContext PipelineResult.FaceDetected(primaryFace, frameWidth, frameHeight)
            }

            // Run Liveness check on the selected BestShot face crop
            val livenessResult = livenessDetector.checkLiveness(bestShot.faceBitmap)
            if (!livenessResult.isReal) {
                return@withContext PipelineResult.LivenessFailed(livenessResult)
            }

            // Extract 128/512-dimensional vector if Liveness passes
            val vector = embedder.extractEmbedding(bestShot.faceBitmap)

            return@withContext PipelineResult.Completed(
                bestShot = bestShot,
                liveness = livenessResult,
                embedding = vector,
            )
        }

    override fun release() {
        detector.release()
        bestShotSelector.reset()
        livenessDetector.release()
        embedder.release()
    }
}
