package com.company.pos.ai.detector

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.ai.model.OnnxSessions
import com.company.pos.domain.DetectorInput
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import timber.log.Timber

/**
 * Face detector: YuNet 2023mar through ONNX Runtime on 2 threads (4-core Cortex-A53, no NPU).
 * Without the model file or after any inference error it reports no face: there is no
 * stand-in detection, so a missing model can never look like a recognised customer.
 */
class FaceDetector(
    context: Context,
    val inputSize: Int = DetectorInput.DEFAULT_SIZE,
    scoreThreshold: Float = DEFAULT_SCORE_THRESHOLD,
    nmsThreshold: Float = DEFAULT_NMS_THRESHOLD,
) {
    private val decoder =
        YuNetDecoder(inputSize = inputSize, scoreThreshold = scoreThreshold, nmsThreshold = nmsThreshold)
    private val modelAsset = modelAssetFor(inputSize)
    private val environment: OrtEnvironment?
    private val session: OrtSession?

    private val canvas = Bitmap.createBitmap(inputSize, inputSize, Bitmap.Config.ARGB_8888)
    private val pixels = IntArray(inputSize * inputSize)
    private val scalingPaint = Paint(Paint.FILTER_BITMAP_FLAG)
    private val inputPlanes: FloatBuffer =
        ByteBuffer
            .allocateDirect(BGR_CHANNELS * inputSize * inputSize * Float.SIZE_BYTES)
            .order(ByteOrder.nativeOrder())
            .asFloatBuffer()
    private val inference = Any()

    init {
        var loadedEnvironment: OrtEnvironment? = null
        var loadedSession: OrtSession? = null

        try {
            val modelBytes = context.assets.open(modelAsset).use { it.readBytes() }
            loadedEnvironment = OrtEnvironment.getEnvironment()
            loadedSession = OnnxSessions.create(loadedEnvironment, modelBytes, modelAsset)
        } catch (error: Exception) {
            Timber.e(error, "face detector model could not be loaded: %s", modelAsset)
        }

        Timber.i("face detector: YuNet input %dx%d", inputSize, inputSize)

        environment = loadedEnvironment
        session = loadedSession
    }

    /** Whether the model file was found and loaded; without it no face is ever found. */
    val isLoaded: Boolean get() = session != null

    /** Releases the model session; the detector finds no face afterwards. */
    fun close() =
        synchronized(inference) {
            session?.close()
        }

    /** Faces in [bitmap] coordinates, best first. Empty when none is found or the model is absent. */
    fun detectFaces(bitmap: Bitmap): List<FaceBoundingBox> = synchronized(inference) { detect(bitmap) }

    /**
     * Runs the model once on a blank frame, for the shift-readiness check: true when the inference
     * completes, false when the model is absent or the runtime fails. No camera frame is involved.
     */
    fun selfTest(): Boolean =
        synchronized(inference) {
            if (session == null) {
                return@synchronized false
            }

            val blank = Bitmap.createBitmap(inputSize, inputSize, Bitmap.Config.ARGB_8888)

            try {
                infer(blank)
                true
            } catch (error: Exception) {
                Timber.e(error, "face detector self-test failed")
                false
            } finally {
                blank.recycle()
            }
        }

    private fun detect(bitmap: Bitmap): List<FaceBoundingBox> =
        try {
            infer(bitmap)
        } catch (error: Exception) {
            Timber.e(error, "face detection failed")
            emptyList()
        }

    private fun infer(bitmap: Bitmap): List<FaceBoundingBox> {
        val activeSession = session ?: return emptyList()
        val activeEnvironment = environment ?: return emptyList()
        val letterbox = Letterbox(bitmap.width, bitmap.height, inputSize)
        val input = bgrPlanes(bitmap, letterbox)

        return OnnxTensor
            .createTensor(
                activeEnvironment,
                input,
                longArrayOf(
                    BATCH_SIZE,
                    BGR_CHANNELS.toLong(),
                    inputSize.toLong(),
                    inputSize.toLong(),
                ),
            ).use { tensor ->
                activeSession.run(mapOf(activeSession.inputNames.first() to tensor)).use { result ->
                    val heads =
                        result.associate { (name, value) ->
                            val buffer = (value as OnnxTensor).floatBuffer
                            name to FloatArray(buffer.remaining()).also { buffer.get(it) }
                        }

                    decoder.decode(heads).map { toBoundingBox(it, letterbox) }
                }
            }
    }

    private fun toBoundingBox(
        face: FaceDetection,
        letterbox: Letterbox,
    ): FaceBoundingBox =
        FaceBoundingBox(
            rect =
                RectF(
                    letterbox.toSource(face.left).coerceAtLeast(0f),
                    letterbox.toSource(face.top).coerceAtLeast(0f),
                    letterbox.toSource(face.right).coerceAtMost(letterbox.sourceWidth.toFloat()),
                    letterbox.toSource(face.bottom).coerceAtMost(letterbox.sourceHeight.toFloat()),
                ),
            score = face.score,
            landmarks = FloatArray(face.landmarks.size) { letterbox.toSource(face.landmarks[it]) },
        )

    /**
     * YuNet expects BGR planes of raw 0..255 values; the frame is scaled in at the top-left. The
     * canvas, the pixel array and the direct float buffer are the same objects for every frame:
     * rebuilding them cost about 10 MB of garbage per frame, and a direct buffer is handed to ONNX
     * Runtime without a copy.
     */
    private fun bgrPlanes(
        bitmap: Bitmap,
        letterbox: Letterbox,
    ): FloatBuffer {
        val size = inputSize

        Canvas(canvas).apply {
            drawColor(Color.BLACK)
            drawBitmap(
                bitmap,
                Rect(0, 0, bitmap.width, bitmap.height),
                Rect(0, 0, letterbox.scaledWidth, letterbox.scaledHeight),
                scalingPaint,
            )
        }
        canvas.getPixels(pixels, 0, size, 0, 0, size, size)

        val planes = inputPlanes

        planes.clear()

        for (index in pixels.indices) {
            val pixel = pixels[index]

            planes.put(index, (pixel and BYTE_MASK).toFloat())
            planes.put(size * size + index, ((pixel shr GREEN_SHIFT) and BYTE_MASK).toFloat())
            planes.put(2 * size * size + index, ((pixel shr RED_SHIFT) and BYTE_MASK).toFloat())
        }

        return planes
    }

    companion object {
        private const val MODEL_ASSET_640 = "models/face_detection_yunet_2023mar.onnx"
        private const val MODEL_ASSET_320 = "models/face_detection_yunet_2023mar_320.onnx"
        const val DEFAULT_SCORE_THRESHOLD = 0.6f
        const val DEFAULT_NMS_THRESHOLD = 0.3f

        /** The model file of a detector input; each size has its own, the 320 one derived from the 640 one. */
        fun modelAssetFor(inputSize: Int): String =
            when (inputSize) {
                DetectorInput.FULL_SIZE -> MODEL_ASSET_640
                DetectorInput.DEFAULT_SIZE -> MODEL_ASSET_320
                else -> throw IllegalArgumentException("no YuNet model for the input size $inputSize")
            }

        private const val BATCH_SIZE = 1L
        private const val BGR_CHANNELS = 3
        private const val RED_SHIFT = 16
        private const val GREEN_SHIFT = 8
        private const val BYTE_MASK = 0xFF
    }
}
