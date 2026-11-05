package com.company.pos.ai.embedder

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import android.graphics.Bitmap
import java.nio.FloatBuffer
import kotlin.math.sqrt
import timber.log.Timber

/**
 * MobileFaceNet / SFace INT8 Feature Extractor (Embedder).
 * Extracts a normalized 128-d or 512-d FloatArray vector from a face crop for backend Qdrant matching.
 */
class FaceEmbedder(
    private val context: Context,
) {
    private var ortEnv: OrtEnvironment? = null
    private var ortSession: OrtSession? = null
    private var isInitialized = false

    init {
        try {
            val modelBytes = loadModelFromAssets("models/face_embedder_int8.onnx")
            if (modelBytes != null) {
                ortEnv = OrtEnvironment.getEnvironment()
                val sessionOptions =
                    OrtSession.SessionOptions().apply {
                        setIntraOpNumThreads(2)
                        setInterOpNumThreads(2)
                    }
                ortSession = ortEnv?.createSession(modelBytes, sessionOptions)
                isInitialized = true
            }
        } catch (e: Exception) {
            Timber.e(e, "face embedder model could not be loaded")
            isInitialized = false
        }
    }

    /**
     * Extracts L2-normalized 128-dimensional embedding vector from 112x112 face crop.
     */
    fun extractEmbedding(faceCrop: Bitmap): FloatArray {
        if (!isInitialized || ortSession == null || ortEnv == null) {
            // Scaffold fallback synthetic embedding vector for initial dev & testing
            return generateMockEmbedding(128)
        }

        val inputWidth = 112
        val inputHeight = 112
        val resized = Bitmap.createScaledBitmap(faceCrop, inputWidth, inputHeight, true)

        val inputBuffer = FloatBuffer.allocate(1 * 3 * inputHeight * inputWidth)
        val pixels = IntArray(inputWidth * inputHeight)
        resized.getPixels(pixels, 0, inputWidth, 0, 0, inputWidth, inputHeight)

        var count = 0
        for (y in 0 until inputHeight) {
            for (x in 0 until inputWidth) {
                val pixel = pixels[y * inputWidth + x]
                val r = (((pixel shr 16) and 0xFF) - 127.5f) / 128f
                val g = (((pixel shr 8) and 0xFF) - 127.5f) / 128f
                val b = ((pixel and 0xFF) - 127.5f) / 128f

                inputBuffer.put(count, r)
                inputBuffer.put(count + (inputWidth * inputHeight), g)
                inputBuffer.put(count + (2 * inputWidth * inputHeight), b)
                count++
            }
        }

        val inputName = ortSession?.inputNames?.iterator()?.next() ?: "input"
        val inputTensor =
            OnnxTensor.createTensor(
                ortEnv,
                inputBuffer,
                longArrayOf(1, 3, inputHeight.toLong(), inputWidth.toLong()),
            )

        var rawVector = FloatArray(128)
        val results = ortSession?.run(mapOf(inputName to inputTensor))
        inputTensor.close()

        results?.use { output ->
            rawVector = (output[0].value as Array<FloatArray>)[0]
        }

        if (resized != faceCrop) resized.recycle()
        return l2Normalize(rawVector)
    }

    /**
     * Applies L2 Unit Normalization to feature vector.
     */
    private fun l2Normalize(vector: FloatArray): FloatArray {
        var normSq = 0f
        for (v in vector) {
            normSq += v * v
        }
        val norm = sqrt(normSq.toDouble()).toFloat()
        if (norm <= 1e-6f) return vector

        val normalized = FloatArray(vector.size)
        for (i in vector.indices) {
            normalized[i] = vector[i] / norm
        }
        return normalized
    }

    private fun generateMockEmbedding(size: Int): FloatArray {
        val mock = FloatArray(size) { (it % 10) * 0.05f + 0.1f }
        return l2Normalize(mock)
    }

    private fun loadModelFromAssets(assetPath: String): ByteArray? =
        try {
            context.assets.open(assetPath).use { it.readBytes() }
        } catch (_: Exception) {
            null
        }

    fun release() {
        ortSession?.close()
        ortEnv?.close()
        isInitialized = false
    }
}
