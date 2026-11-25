package com.company.pos.ai.bestshot

import android.graphics.Bitmap
import android.graphics.Matrix
import android.os.SystemClock
import com.company.pos.ai.align.FaceAligner
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.ai.model.FrameQuality
import com.company.pos.utils.ImageUtils
import kotlin.math.abs

data class BestShotCandidate(
    val faceBitmap: Bitmap,
    /** The wide view around the face for the server's liveness check; null when it cannot be cut. */
    val contextBitmap: Bitmap?,
    val boundingBox: FaceBoundingBox,
    val quality: FrameQuality,
    val totalScore: Float,
)

/**
 * Edge AI BestShot Selector module.
 * Evaluates frame quality metrics across a sequence of video frames and retains only the single
 * highest-quality, sharpest, centered aligned face crop to send to the server.
 */
class BestShotSelector(
    private val minSharpnessThreshold: Float = DEFAULT_MIN_SHARPNESS_THRESHOLD,
    private val minFaceAreaRatio: Float = DEFAULT_MIN_FACE_AREA_RATIO,
    private val maxFaceAreaRatio: Float = DEFAULT_MAX_FACE_AREA_RATIO,
    private val policy: BestShotPolicy = BestShotPolicy(),
) {
    private var bestCandidate: BestShotCandidate? = null
    private var windowStartTime = 0L

    /** Drops what an earlier session collected, recycling its bitmaps, and starts the window now. */
    fun startNewSession() {
        reset()
        windowStartTime = SystemClock.elapsedRealtime()
    }

    /**
     * Evaluates a frame and retains only the highest-scoring candidate, recycling the lower one immediately.
     */
    fun offerFrame(
        frameBitmap: Bitmap,
        face: FaceBoundingBox,
        frameWidth: Int,
        frameHeight: Int,
    ): BestShotCandidate? {
        val currentTime = SystemClock.elapsedRealtime()
        if (windowStartTime == 0L) {
            windowStartTime = currentTime
        }

        // 1. Calculate face area ratio relative to full frame
        val frameArea = (frameWidth * frameHeight).toFloat()
        val faceArea = face.rect.width() * face.rect.height()
        val areaRatio = if (frameArea > 0f) faceArea / frameArea else 0f

        if (areaRatio < minFaceAreaRatio || areaRatio > maxFaceAreaRatio) {
            return null
        }

        // 2. Align the face to the 112x112 template from its landmarks
        val faceCrop = FaceAligner.align(frameBitmap, face.landmarks) ?: return null

        // 3. Calculate sharpness score via Laplacian variance
        val sharpness = ImageUtils.calculateSharpnessScore(faceCrop)
        if (sharpness < minSharpnessThreshold) {
            faceCrop.recycle()
            return null
        }

        // 4. Calculate centering score
        val frameCenterX = frameWidth / 2f
        val frameCenterY = frameHeight / 2f
        val faceCenterX = face.rect.centerX()
        val faceCenterY = face.rect.centerY()

        val dx = abs(faceCenterX - frameCenterX) / frameCenterX
        val dy = abs(faceCenterY - frameCenterY) / frameCenterY
        val centeringScore = (1f - (dx + dy) / 2f).coerceIn(0f, 1f)

        // 5. Calculate composite total quality score
        val totalScore =
            (sharpness * SHARPNESS_WEIGHT) + (face.score * SCORE_WEIGHT) + (centeringScore * CENTERING_WEIGHT)

        val quality =
            FrameQuality(
                sharpnessScore = sharpness,
                isCentered = centeringScore > CENTERED_THRESHOLD,
            )

        val candidate =
            BestShotCandidate(
                faceBitmap = faceCrop,
                contextBitmap = cutContext(frameBitmap, face),
                boundingBox = face,
                quality = quality,
                totalScore = totalScore,
            )

        val currentBest = bestCandidate
        if (currentBest == null || candidate.totalScore > currentBest.totalScore) {
            currentBest?.let(::recycle)
            bestCandidate = candidate
        } else {
            recycle(candidate)
        }

        // Return the best shot at once for a good face, otherwise when the window has passed
        if (policy.shouldSend(quality.isCentered, face.score, currentTime - windowStartTime)) {
            return selectAndClearBest()
        }

        return null
    }

    /**
     * Returns the highest-scoring candidate retained for this window and clears internal state.
     */
    private fun selectAndClearBest(): BestShotCandidate? {
        val best = bestCandidate ?: return null

        bestCandidate = null
        windowStartTime = 0L
        return best
    }

    fun reset() {
        bestCandidate?.let(::recycle)
        bestCandidate = null
        windowStartTime = 0L
    }

    private fun recycle(candidate: BestShotCandidate) {
        if (!candidate.faceBitmap.isRecycled) candidate.faceBitmap.recycle()
        candidate.contextBitmap?.takeIf { !it.isRecycled }?.recycle()
    }

    /**
     * Copies the wide view out of the frame now: the frame's pixels are reused for the next
     * camera image, so a later copy would show another moment.
     */
    private fun cutContext(
        frame: Bitmap,
        face: FaceBoundingBox,
    ): Bitmap? {
        val region =
            ContextRegion.around(
                face.rect.left,
                face.rect.top,
                face.rect.right,
                face.rect.bottom,
                frame.width,
                frame.height,
            ) ?: return null
        val (width, height) = region.outputSize()
        val scale = Matrix().apply { setScale(width.toFloat() / region.width, height.toFloat() / region.height) }

        return Bitmap.createBitmap(frame, region.left, region.top, region.width, region.height, scale, true)
    }

    companion object {
        const val DEFAULT_MIN_SHARPNESS_THRESHOLD = 50f
        const val DEFAULT_MIN_FACE_AREA_RATIO = 0.08f
        const val DEFAULT_MAX_FACE_AREA_RATIO = 0.65f
        private const val SHARPNESS_WEIGHT = 0.5f
        private const val SCORE_WEIGHT = 300f
        private const val CENTERING_WEIGHT = 100f
        private const val CENTERED_THRESHOLD = 0.7f
    }
}
