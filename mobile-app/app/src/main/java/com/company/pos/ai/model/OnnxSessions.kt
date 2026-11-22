package com.company.pos.ai.model

import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtException
import ai.onnxruntime.OrtProvider
import ai.onnxruntime.OrtSession
import timber.log.Timber

/**
 * One place that decides how an on-device model runs, so the detector and the liveness model
 * use the hardware the same way:
 *
 * - all cores but one for a model's own work (the camera, the UI and the other model need the
 *   remaining one), at most four: on a 4-core Cortex-A53 that is three threads instead of two;
 * - the full set of graph optimisations (fused operators, constant folding);
 * - XNNPACK, the runtime's kernels tuned for ARM NEON and x86 SIMD, when the runtime was built
 *   with it; if it refuses the model, the plain CPU provider takes over and the app still works.
 */
object OnnxSessions {
    /** Threads for one model: all cores but one, between one and four. */
    fun threadsFor(cores: Int): Int = (cores - 1).coerceIn(1, MAX_THREADS)

    /** A session for [model] (the model file's bytes); [name] only labels the log lines. */
    fun create(
        environment: OrtEnvironment,
        model: ByteArray,
        name: String,
        cores: Int = Runtime.getRuntime().availableProcessors(),
    ): OrtSession {
        val threads = threadsFor(cores)

        if (OrtProvider.XNNPACK in OrtEnvironment.getAvailableProviders()) {
            try {
                val session = environment.createSession(model, options(threads, xnnpack = true))

                Timber.i("model %s: XNNPACK with %d threads", name, threads)

                return session
            } catch (error: OrtException) {
                Timber.w(error, "model %s: XNNPACK refused the model, the plain CPU provider runs it", name)
            }
        }

        val session = environment.createSession(model, options(threads, xnnpack = false))

        Timber.i("model %s: CPU with %d threads", name, threads)

        return session
    }

    private fun options(
        threads: Int,
        xnnpack: Boolean,
    ): OrtSession.SessionOptions =
        OrtSession.SessionOptions().apply {
            setOptimizationLevel(OrtSession.SessionOptions.OptLevel.ALL_OPT)
            setExecutionMode(OrtSession.SessionOptions.ExecutionMode.SEQUENTIAL)
            setInterOpNumThreads(1)

            if (xnnpack) {
                // XNNPACK keeps its own pool; the runtime's pool would only compete with it.
                setIntraOpNumThreads(1)
                addXnnpack(mapOf("intra_op_num_threads" to threads.toString()))
            } else {
                setIntraOpNumThreads(threads)
            }
        }

    private const val MAX_THREADS = 4
}
