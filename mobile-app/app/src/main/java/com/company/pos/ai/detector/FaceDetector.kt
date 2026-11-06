package com.company.pos.ai.detector

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import com.company.pos.ai.model.FaceBoundingBox
import java.nio.FloatBuffer
import timber.log.Timber

/**
 * Face detector: YuNet 2023mar through ONNX Runtime on 2 threads (4-core Cortex-A53, no NPU).
 * Without the model file or after any inference error it reports no face: there is no
 * stand-in detection, so a missing model can never look like a recognised customer.
 */
class FaceDetector(
    context: Context,
    scoreThreshold: Float = DEFAULT_SCORE_THRESHOLD,
    nmsThreshold: Float = DEFAULT_NMS_THRESHOLD,
) {
    private val decoder = YuNetDecoder(scoreThreshold = scoreThreshold, nmsThreshold = nmsThreshold)
    private val environment: OrtEnvironment?
    private val session: OrtSession?

    init {
        var loadedEnvironment: OrtEnvironment? = null
        var loadedSession: OrtSession? = null

        try {
            val modelBytes = context.assets.open(MODEL_ASSET).use { it.readBytes() }
            loadedEnvironment = OrtEnvironment.getEnvironment()
            loadedSession =
                loadedEnvironment.createSession(
                    modelBytes,
                    OrtSession.SessionOptions().apply {
                        setIntraOpNumThreads(2)
                        setInterOpNumThreads(1)
                        setOptimizationLevel(OrtSession.SessionOptions.OptLevel.BASIC_OPT)
                    },
                )
        } catch (error: Exception) {
            Timber.e(error, "face detector model could not be loaded: %s", MODEL_ASSET)
        }

        environment = loadedEnvironment
        session = loadedSession
    }

    /** Faces in [bitmap] coordinates, best first. Empty when none is found or the model is absent. */
    fun detectFaces(bitmap: Bitmap): List<FaceBoundingBox> {
        val activeSession = session ?: return emptyList()
        val activeEnvironment = environment ?: return emptyList()
        val letterbox = Letterbox(bitmap.width, bitmap.height)

        return try {
            val input = bgrPlanes(bitmap, letterbox)

            OnnxTensor
                .createTensor(
                    activeEnvironment,
                    input,
                    longArrayOf(1, 3, YuNetDecoder.INPUT_SIZE.toLong(), YuNetDecoder.INPUT_SIZE.toLong()),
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
        } catch (error: Exception) {
            Timber.e(error, "face detection failed")
            emptyList()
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

    /** YuNet expects BGR planes of raw 0..255 values; the frame is scaled in at the top-left. */
    private fun bgrPlanes(
        bitmap: Bitmap,
        letterbox: Letterbox,
    ): FloatBuffer {
        val size = YuNetDecoder.INPUT_SIZE
        val canvasBitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val pixels = IntArray(size * size)

        Canvas(canvasBitmap).apply {
            drawColor(Color.BLACK)
            drawBitmap(
                Bitmap.createScaledBitmap(bitmap, letterbox.scaledWidth, letterbox.scaledHeight, true),
                0f,
                0f,
                Paint(Paint.FILTER_BITMAP_FLAG),
            )
        }
        canvasBitmap.getPixels(pixels, 0, size, 0, 0, size, size)
        canvasBitmap.recycle()

        val planes = FloatBuffer.allocate(3 * size * size)

        for (index in pixels.indices) {
            val pixel = pixels[index]

            planes.put(index, (pixel and 0xFF).toFloat())
            planes.put(size * size + index, ((pixel shr 8) and 0xFF).toFloat())
            planes.put(2 * size * size + index, ((pixel shr 16) and 0xFF).toFloat())
        }

        return planes
    }

    fun release() {
        session?.close()
    }

    companion object {
        const val MODEL_ASSET = "models/face_detection_yunet_2023mar.onnx"
        const val DEFAULT_SCORE_THRESHOLD = 0.6f
        const val DEFAULT_NMS_THRESHOLD = 0.3f
    }
}
