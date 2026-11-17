package com.company.pos.ai.liveness

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtException
import ai.onnxruntime.OrtSession
import android.content.Context
import android.graphics.Bitmap
import com.company.pos.domain.LivenessHint
import com.company.pos.domain.LivenessVerdict
import java.io.IOException
import java.nio.FloatBuffer
import kotlin.math.exp
import timber.log.Timber

/**
 * Light on-device anti-spoofing hint (MiniFASNet INT8). It is advisory input for the server,
 * which re-checks liveness with its own model; nothing on the terminal accepts or rejects a
 * customer because of it. Without a loaded model, or when inference fails, the hint is
 * [LivenessHint.UNAVAILABLE]. The two thresholds are not calibrated yet (ROADMAP S8).
 */
class LivenessDetector(
    private val context: Context,
    private val liveAtLeast: Float = 0.85f,
    private val spoofAtMost: Float = 0.15f,
) {
    private var ortEnv: OrtEnvironment? = null
    private var ortSession: OrtSession? = null
    private var isInitialized = false

    init {
        try {
            val modelBytes = loadModelFromAssets(MODEL_ASSET)
            if (modelBytes != null) {
                ortEnv = OrtEnvironment.getEnvironment()
                val sessionOptions =
                    OrtSession.SessionOptions().apply {
                        setIntraOpNumThreads(2)
                        setInterOpNumThreads(2)
                    }
                ortSession = ortEnv?.createSession(modelBytes, sessionOptions)
                isInitialized = true
            } else {
                Timber.w("liveness model is not packaged; the server decides liveness alone")
            }
        } catch (e: OrtException) {
            Timber.e(e, "liveness detector model could not be loaded")
            isInitialized = false
        }
    }

    /** Whether the on-device liveness model is loaded; without it the hint is always unavailable. */
    val isLoaded: Boolean get() = isInitialized

    /** Reads the liveness hint of an aligned face crop. */
    fun readHint(faceCrop: Bitmap): LivenessHint {
        val session = ortSession
        val environment = ortEnv

        if (!isInitialized || session == null || environment == null) {
            return LivenessHint.UNAVAILABLE
        }

        val resized = Bitmap.createScaledBitmap(faceCrop, INPUT_SIZE, INPUT_SIZE, true)

        try {
            val realScore = realProbability(session, environment, resized) ?: return LivenessHint.UNAVAILABLE

            return LivenessHint(
                verdict =
                    when {
                        realScore >= liveAtLeast -> LivenessVerdict.LIVE
                        realScore <= spoofAtMost -> LivenessVerdict.SPOOF
                        else -> LivenessVerdict.UNCERTAIN
                    },
                score = realScore.coerceIn(0f, 1f),
                modelId = MODEL_ID,
                modelVersion = MODEL_VERSION,
            )
        } catch (e: OrtException) {
            Timber.e(e, "liveness inference failed")

            return LivenessHint.UNAVAILABLE
        } catch (e: RuntimeException) {
            Timber.e(e, "liveness model output is unusable")

            return LivenessHint.UNAVAILABLE
        } finally {
            if (resized != faceCrop) resized.recycle()
        }
    }

    /** Softmax probability of the "real face" class, or null when the model output is unusable. */
    private fun realProbability(
        session: OrtSession,
        environment: OrtEnvironment,
        resized: Bitmap,
    ): Float? {
        val plane = INPUT_SIZE * INPUT_SIZE
        val inputBuffer = FloatBuffer.allocate(3 * plane)
        val pixels = IntArray(plane)

        resized.getPixels(pixels, 0, INPUT_SIZE, 0, 0, INPUT_SIZE, INPUT_SIZE)

        // MiniFASNet RGB normalisation: (pixel - mean) / std
        for (index in 0 until plane) {
            val pixel = pixels[index]

            inputBuffer.put(index, ((((pixel shr 16) and 0xFF) / 255f) - MEAN[0]) / STD[0])
            inputBuffer.put(index + plane, ((((pixel shr 8) and 0xFF) / 255f) - MEAN[1]) / STD[1])
            inputBuffer.put(index + 2 * plane, (((pixel and 0xFF) / 255f) - MEAN[2]) / STD[2])
        }

        val inputName = session.inputNames.iterator().next()

        val shape = longArrayOf(1, 3, INPUT_SIZE.toLong(), INPUT_SIZE.toLong())

        return OnnxTensor.createTensor(environment, inputBuffer, shape).use { tensor ->
            session.run(mapOf(inputName to tensor)).use { output ->
                @Suppress("UNCHECKED_CAST")
                val raw = (output[0].value as Array<FloatArray>)[0]

                softmax(raw).getOrNull(REAL_CLASS_INDEX)
            }
        }
    }

    private fun softmax(logits: FloatArray): FloatArray {
        val max = logits.maxOrNull() ?: return FloatArray(0)
        val exps = FloatArray(logits.size) { exp(logits[it] - max) }
        val sum = exps.sum()

        return FloatArray(exps.size) { exps[it] / sum }
    }

    private fun loadModelFromAssets(assetPath: String): ByteArray? =
        try {
            context.assets.open(assetPath).use { it.readBytes() }
        } catch (_: IOException) {
            null
        }

    fun release() {
        ortSession?.close()
        ortEnv?.close()
        isInitialized = false
    }

    private companion object {
        const val MODEL_ASSET = "models/liveness_minifasnet_int8.onnx"
        const val MODEL_ID = "minifasnet_int8"
        const val MODEL_VERSION = "unversioned"
        const val INPUT_SIZE = 80
        const val REAL_CLASS_INDEX = 1
        val MEAN = floatArrayOf(0.485f, 0.456f, 0.406f)
        val STD = floatArrayOf(0.229f, 0.224f, 0.225f)
    }
}
