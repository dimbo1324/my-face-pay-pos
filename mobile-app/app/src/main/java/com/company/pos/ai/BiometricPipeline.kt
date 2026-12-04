package com.company.pos.ai

import android.content.Context
import android.graphics.Bitmap
import com.company.pos.ai.bestshot.BestShotCandidate
import com.company.pos.ai.bestshot.BestShotSelector
import com.company.pos.ai.detector.FaceDetector
import com.company.pos.ai.liveness.LivenessDetector
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.domain.DetectorInput
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.QualityScores
import com.company.pos.utils.CloseOnceImageProxy
import com.company.pos.utils.FrameBuffers
import com.company.pos.utils.ImageUtils
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import timber.log.Timber

sealed interface PipelineResult {
    data object NoFaceDetected : PipelineResult

    /**
     * No face, and the frame itself holds no picture (black, covered lens, one flat colour): the
     * camera is probably not delivering. Everywhere a lost face is handled this counts as one.
     */
    data object BlankFrame : PipelineResult

    /** A second person stands about as close as the customer; nothing is chosen and nothing is sent. */
    data object SeveralPeople : PipelineResult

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

/** What the pipeline can say about itself, for the diagnostics screen. */
data class ProcessorDiagnostics(
    val detectorLoaded: Boolean,
    val livenessModelLoaded: Boolean,
    /** The camera frame layout last seen, or null when no frame has arrived yet. */
    val frameLayout: String?,
    val timings: Map<Stage, StageStats>,
) {
    companion object {
        val NONE =
            ProcessorDiagnostics(
                detectorLoaded = false,
                livenessModelLoaded = false,
                frameLayout = null,
                timings = emptyMap(),
            )
    }
}

/**
 * What one self-test of the on-device models found, for the shift-readiness check:
 * [detectorRanMs] is how long the detector took on a blank frame, null when it did not run.
 */
data class ModelSelfTest(
    val detectorLoaded: Boolean,
    val detectorRanMs: Long?,
    val livenessLoaded: Boolean,
) {
    companion object {
        val NONE = ModelSelfTest(detectorLoaded = false, detectorRanMs = null, livenessLoaded = false)
    }
}

/**
 * Turns camera frames into biometric results; the seam that lets the UI be tested. The pipeline
 * closes the frame early, once converted, so the camera can deliver the next one; the caller
 * still closes it on every path.
 */
interface FaceFrameProcessor {
    fun startNewTransaction()

    suspend fun processFrame(imageProxy: CloseOnceImageProxy): PipelineResult

    /**
     * Finds the customer's face and its landmarks without collecting a best shot: what the
     * smile confirmation needs. A stand-in may answer like [processFrame].
     */
    suspend fun trackFace(imageProxy: CloseOnceImageProxy): PipelineResult = processFrame(imageProxy)

    /** What the processor knows about its own state; nothing for a stand-in. */
    fun diagnostics(): ProcessorDiagnostics = ProcessorDiagnostics.NONE

    /** Waits for the models and runs the detector once on a blank frame; nothing for a stand-in. */
    suspend fun selfTest(): ModelSelfTest = ModelSelfTest.NONE
}

/**
 * On-device pipeline: face detection -> best shot -> aligned 112x112 crop -> liveness hint.
 * There is no embedding here: the server computes the only authoritative one. Heavy inference
 * runs on Dispatchers.Default, never on the main thread, and one frame at a time: the buffers and
 * the collected candidates are not thread-safe, and the checkout and the enrollment share one
 * pipeline.
 */
class BiometricPipeline(
    context: Context,
    private val detectorInputSize: () -> Int = { DetectorInput.DEFAULT_SIZE },
) : FaceFrameProcessor {
    private val appContext = context.applicationContext
    private val loading = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /**
     * The two models load on a background thread as soon as the pipeline exists: reading and
     * optimising them takes hundreds of milliseconds, which the app's start must not wait for.
     * The first frame waits for them only if the customer is faster than the loading.
     */
    private val models: Deferred<Models> =
        loading.async {
            val detector = FaceDetector(appContext, detectorInputSize())

            Models(detector, LivenessDetector(appContext)).also { loaded = it }
        }

    @Volatile
    private var loaded: Models? = null
    private val bestShotSelector = BestShotSelector()
    private val buffers = FrameBuffers()
    private val primaryFaces = PrimaryFacePolicy()
    private val oneFrameAtATime = Mutex()
    private val newSessionRequested = AtomicBoolean(false)

    @Volatile
    private var lastLayout: String? = null
    private val frameReporter = FrameReporter()

    /** How long each step of a frame takes on this device; read by the diagnostics screen. */
    val timings = StageTimings()

    /**
     * Called on the main thread while a frame may still be analysed; the next frame drops the
     * candidates on the analysis side, so the two never touch them at once.
     */
    override fun startNewTransaction() {
        newSessionRequested.set(true)
    }

    override suspend fun processFrame(imageProxy: CloseOnceImageProxy): PipelineResult =
        analyse(imageProxy, collect = true)

    override suspend fun trackFace(imageProxy: CloseOnceImageProxy): PipelineResult =
        analyse(imageProxy, collect = false)

    /** Detects and chooses the customer's face; with [collect] it also feeds the best shot. */
    private suspend fun analyse(
        imageProxy: CloseOnceImageProxy,
        collect: Boolean,
    ): PipelineResult =
        oneFrameAtATime.withLock {
            withContext(Dispatchers.Default) {
                val ready = models.await()
                val detector = detectorFor(ready)
                val livenessDetector = ready.liveness

                if (newSessionRequested.getAndSet(false)) {
                    bestShotSelector.startNewSession()
                    frameReporter.startNewSession()
                }

                val sourceWidth = imageProxy.width
                val sourceHeight = imageProxy.height
                val trace = FrameTrace(timings)
                var outcome = OUTCOME_ERROR

                try {
                    analyseFrame(imageProxy, collect, trace, detector, livenessDetector)
                        .also { outcome = outcomeOf(it) }
                } finally {
                    frameReporter.onFrame(trace.finish(sourceWidth, sourceHeight, outcome))
                }
            }
        }

    /** The detector of the size the settings ask for now; swapped between frames, under the frame lock. */
    private fun detectorFor(ready: Models): FaceDetector {
        val wanted = detectorInputSize()

        if (ready.detector.inputSize != wanted) {
            val previous = ready.detector

            ready.detector = FaceDetector(appContext, wanted)
            previous.close()
        }

        return ready.detector
    }

    private fun analyseFrame(
        imageProxy: CloseOnceImageProxy,
        collect: Boolean,
        trace: FrameTrace,
        detector: FaceDetector,
        livenessDetector: LivenessDetector,
    ): PipelineResult {
        val bitmap =
            trace.measure(Stage.CONVERT) { ImageUtils.imageProxyToBitmap(imageProxy, buffers) }
                ?: return PipelineResult.NoFaceDetected

        logLayout(imageProxy)

        // The camera may deliver the next frame while this one is searched; nothing reads the planes below.
        imageProxy.close()

        val frameWidth = bitmap.width
        val frameHeight = bitmap.height
        // The frame bitmap belongs to `buffers` and is reused by the next frame; the selector
        // copies what it keeps, so nothing below holds on to it or recycles it.
        val bestShot =
            run {
                val faces = trace.measure(Stage.DETECT) { detector.detectFaces(bitmap) }
                val primaryFace =
                    when (val choice = primaryFaces.choose(faces.map { it.region() })) {
                        FaceSelection.NoFace -> {
                            return noFaceResult(bitmap)
                        }

                        FaceSelection.SeveralPeople -> {
                            // Whatever was collected while one person stood there must not be sent now.
                            bestShotSelector.reset()
                            Timber.i("several people in the frame (%d faces): nothing is sent", faces.size)

                            return PipelineResult.SeveralPeople
                        }

                        is FaceSelection.Single -> {
                            faces[choice.index]
                        }
                    }

                if (!collect) {
                    return PipelineResult.FaceDetected(primaryFace, frameWidth, frameHeight)
                }

                trace.measure(Stage.BEST_SHOT) {
                    bestShotSelector.offerFrame(
                        frameBitmap = bitmap,
                        face = primaryFace,
                        frameWidth = frameWidth,
                        frameHeight = frameHeight,
                    )
                } ?: return PipelineResult.FaceDetected(primaryFace, frameWidth, frameHeight)
            }

        return complete(bestShot, frameWidth, livenessDetector, trace)
    }

    private fun noFaceResult(frame: Bitmap): PipelineResult =
        if (FrameStatistics.sample(frame).isBlank) PipelineResult.BlankFrame else PipelineResult.NoFaceDetected

    /** Reads the liveness hint of [bestShot] and packs it for the server; its bitmaps are recycled here. */
    private fun complete(
        bestShot: BestShotCandidate,
        frameWidth: Int,
        livenessDetector: LivenessDetector,
        trace: FrameTrace,
    ): PipelineResult =
        try {
            val liveness = trace.measure(Stage.LIVENESS) { livenessDetector.readHint(bestShot.faceBitmap) }
            val quality =
                QualityScores(
                    faceConfidence = bestShot.boundingBox.score.coerceIn(0f, 1f),
                    sharpness = bestShot.quality.sharpnessScore.coerceAtLeast(0f),
                    faceWidthRatio = (bestShot.boundingBox.rect.width() / frameWidth).coerceIn(0f, 1f),
                )

            Timber.i("best shot ready: liveness_hint=%s", liveness.verdict)

            val context = bestShot.contextBitmap?.let { ImageUtils.toContextView(it) }

            if (context == null) Timber.w("best shot has no wide view: the server will refuse its liveness")

            PipelineResult.Completed(
                FaceCapture(ImageUtils.toRgb24(bestShot.faceBitmap), quality, liveness, context),
            )
        } finally {
            bestShot.faceBitmap.recycle()
            bestShot.contextBitmap?.recycle()
        }

    /**
     * Writes the camera's frame layout to the log when it changes (the first frame, a different
     * resolution). The durations of the steps are written by [FrameReporter].
     */
    private fun logLayout(imageProxy: CloseOnceImageProxy) {
        val layout = ImageUtils.layoutOf(imageProxy)

        if (layout != null && layout != lastLayout) {
            lastLayout = layout
            Timber.i("camera frame: %s", layout)
        }
    }

    override fun diagnostics() =
        ProcessorDiagnostics(
            detectorLoaded = loaded?.detector?.isLoaded ?: false,
            livenessModelLoaded = loaded?.liveness?.isLoaded ?: false,
            frameLayout = lastLayout,
            timings = timings.snapshot(),
        )

    /** One frame at a time, like the camera frames: the detector's buffers are shared. */
    override suspend fun selfTest(): ModelSelfTest {
        val ready = models.await()

        return withContext(Dispatchers.Default) {
            oneFrameAtATime.withLock {
                val started = System.nanoTime()
                val ran = ready.detector.selfTest()
                val elapsedMs = (System.nanoTime() - started) / NANOS_PER_MILLI

                Timber.i(
                    "model self-test: detector ran=%s in %d ms, liveness loaded=%s",
                    ran,
                    elapsedMs,
                    ready.liveness.isLoaded,
                )
                ModelSelfTest(ready.detector.isLoaded, elapsedMs.takeIf { ran }, ready.liveness.isLoaded)
            }
        }
    }
}

private const val NANOS_PER_MILLI = 1_000_000L
private const val OUTCOME_ERROR = "Error"

private fun outcomeOf(result: PipelineResult): String =
    when (result) {
        PipelineResult.NoFaceDetected -> "NoFace"
        PipelineResult.BlankFrame -> "Blank"
        PipelineResult.SeveralPeople -> "SeveralPeople"
        is PipelineResult.FaceDetected -> "Face"
        is PipelineResult.Completed -> "BestShot"
    }

/** The two on-device models, loaded together. */
private class Models(
    var detector: FaceDetector,
    val liveness: LivenessDetector,
)

private fun FaceBoundingBox.region() = FaceRegion(rect.left, rect.top, rect.right, rect.bottom)
