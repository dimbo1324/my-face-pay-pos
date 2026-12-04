package com.company.pos.ui.components

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CaptureRequest
import android.os.Handler
import android.os.Looper
import android.util.Range
import android.util.Size
import android.view.View
import android.widget.ImageView
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.camera2.interop.Camera2Interop
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.CameraState
import androidx.camera.core.ExperimentalGetImage
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.Observer
import com.company.pos.ai.FrameAnalyzer
import com.company.pos.data.device.CameraBindingLogger
import com.company.pos.data.device.CameraStreamQuirks
import com.company.pos.data.device.FrameRatePolicy
import com.company.pos.data.device.FrameStallDetector
import com.company.pos.data.device.StreamDecision
import com.company.pos.data.device.StreamMode
import com.company.pos.data.device.StreamModePolicy
import com.company.pos.domain.CameraLens
import java.util.concurrent.Executor
import timber.log.Timber

/**
 * Binds one lens to the lifecycle with the streams it can run: a preview plus analysis, or
 * analysis alone with the picture drawn on [frameSink] when the camera stalls with two streams
 * (see [StreamModePolicy]). All methods run on the main thread. Falls back to the other lens
 * when the selected one cannot be bound.
 */
@androidx.annotation.OptIn(ExperimentalGetImage::class)
class CameraPreviewBinder(
    private val lifecycleOwner: LifecycleOwner,
    private val previewView: PreviewView,
    private val displayView: ImageView,
    private val frameSink: CameraPreviewFrameSink,
    private val analysisExecutor: Executor,
    private val onFrameAvailable: (ImageProxy) -> Unit,
    private val quirks: CameraStreamQuirks,
    private val bindingLogger: CameraBindingLogger,
    private val stallDetector: FrameStallDetector,
    private val streamPolicy: StreamModePolicy = StreamModePolicy(),
    private val frameRatePolicy: FrameRatePolicy = FrameRatePolicy(),
) {
    private val handler = Handler(Looper.getMainLooper())
    private var generation = 0
    private var observed: Pair<Camera, Observer<CameraState>>? = null

    fun bind(
        provider: ProcessCameraProvider,
        lens: CameraLens,
    ) {
        provider.unbindAll()

        runCatching { bindLens(provider, lens, fellBack = false, override = null) }
            .recoverCatching { error ->
                Timber.w(error, "camera %s unavailable, trying the other lens", lens)

                bindLens(provider, lens.other(), fellBack = true, override = null)
            }.onFailure { error -> Timber.e(error, "no camera could be bound") }
    }

    fun release(provider: ProcessCameraProvider?) {
        generation++
        handler.removeCallbacksAndMessages(null)
        stopObserving()

        if (provider != null) runCatching { provider.unbindAll() }.onFailure { Timber.w(it, "camera unbind failed") }
    }

    private fun bindLens(
        provider: ProcessCameraProvider,
        bound: CameraLens,
        fellBack: Boolean,
        override: StreamDecision?,
    ) {
        val selector = bound.selector()
        val cameraId = cameraIdOf(provider, selector)
        val decision = override ?: streamPolicy.initial(cameraId != null && quirks.needsSingleStream(cameraId))
        val resolution = resolutionSelector()
        val fps = provider.targetFpsRange(selector, bound, frameRatePolicy)
        val preview =
            if (decision.mode == StreamMode.TWO_STREAMS) {
                Preview
                    .Builder()
                    .setResolutionSelector(resolution)
                    .withTargetFps(fps)
                    .build()
                    .also { it.surfaceProvider = previewView.surfaceProvider }
            } else {
                null
            }
        val analysis = buildAnalysis(resolution, fps, bound, decision.mode)
        val useCases = listOfNotNull(preview, analysis).toTypedArray()

        previewView.visibility = if (preview != null) View.VISIBLE else View.INVISIBLE
        displayView.visibility = if (preview != null) View.GONE else View.VISIBLE

        Timber.i("camera stream mode: id=%s mode=%s reason=%s", cameraId, decision.mode, decision.reason)

        val camera = provider.bindToLifecycle(lifecycleOwner, selector, *useCases)

        runCatching {
            bindingLogger.logBound(camera, bound, fellBack, preview, analysis)?.let { id ->
                analysisExecutor.execute { bindingLogger.logCapabilities(id) }
            }
        }.onFailure { Timber.w(it, "camera binding facts could not be logged") }

        observe(provider, camera, bound, fellBack, cameraId, decision.mode)
    }

    private fun observe(
        provider: ProcessCameraProvider,
        camera: Camera,
        bound: CameraLens,
        fellBack: Boolean,
        cameraId: String?,
        mode: StreamMode,
    ) {
        stopObserving()
        handler.removeCallbacksAndMessages(null)

        val mine = ++generation
        val trouble = { why: String ->
            if (mine == generation) onTrouble(provider, bound, fellBack, cameraId, mode, why)
        }
        val observer =
            Observer<CameraState> { state ->
                val error = state.error

                if (error != null && error.code !in RECOVERABLE_ERRORS) {
                    trouble("camera error code=${error.code}")
                } else if (state.type == CameraState.Type.OPEN) {
                    stallDetector.onOpened()
                    handler.postDelayed({
                        if (stallDetector.isStalled()) {
                            trouble(
                                "no frame for ${FrameStallDetector.DEFAULT_TIMEOUT_MS} ms",
                            )
                        }
                    }, FrameStallDetector.DEFAULT_TIMEOUT_MS)
                }
            }

        camera.cameraInfo.cameraState.observe(lifecycleOwner, observer)
        observed = camera to observer
    }

    private fun onTrouble(
        provider: ProcessCameraProvider,
        bound: CameraLens,
        fellBack: Boolean,
        cameraId: String?,
        mode: StreamMode,
        why: String,
    ) {
        val decision = streamPolicy.onStall(mode)

        if (decision == null) {
            Timber.w("camera %s stalls with one stream (%s), nothing left to switch", cameraId, why)

            return
        }

        Timber.w("camera %s stalls with two streams (%s), switching to one stream", cameraId, why)

        if (cameraId != null) quirks.rememberSingleStream(cameraId)

        stopObserving()
        provider.unbindAll()

        runCatching { bindLens(provider, bound, fellBack, decision) }
            .onFailure { error -> Timber.e(error, "camera %s could not be rebound with one stream", cameraId) }
    }

    private fun buildAnalysis(
        resolution: ResolutionSelector,
        fps: Range<Int>?,
        bound: CameraLens,
        mode: StreamMode,
    ): ImageAnalysis {
        val frames = FrameAnalyzer(onFrameAvailable = onFrameAvailable)
        val analyzer =
            ImageAnalysis.Analyzer { image ->
                stallDetector.onFrame()

                // Drawn before the frame is handed on: the receiver closes it.
                if (mode == StreamMode.SINGLE_STREAM) frameSink.show(image, mirror = bound == CameraLens.FRONT)

                frames.analyze(image)
            }

        return ImageAnalysis
            .Builder()
            .setResolutionSelector(resolution)
            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
            .setOutputImageFormat(ImageAnalysis.OUTPUT_IMAGE_FORMAT_YUV_420_888)
            .withTargetFps(fps)
            .build()
            .also { it.setAnalyzer(analysisExecutor, analyzer) }
    }

    private fun stopObserving() {
        observed?.let { (camera, observer) -> camera.cameraInfo.cameraState.removeObserver(observer) }
        observed = null
    }

    private fun resolutionSelector(): ResolutionSelector =
        ResolutionSelector
            .Builder()
            .setResolutionStrategy(
                ResolutionStrategy(
                    Size(PREVIEW_WIDTH, PREVIEW_HEIGHT),
                    ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER,
                ),
            ).build()

    @androidx.annotation.OptIn(ExperimentalCamera2Interop::class)
    private fun cameraIdOf(
        provider: ProcessCameraProvider,
        selector: CameraSelector,
    ): String? =
        runCatching {
            selector.filter(provider.availableCameraInfos).firstNotNullOfOrNull { Camera2CameraInfo.from(it).cameraId }
        }.getOrNull()

    private companion object {
        const val PREVIEW_WIDTH = 640
        const val PREVIEW_HEIGHT = 480
        val RECOVERABLE_ERRORS = setOf(CameraState.ERROR_CAMERA_IN_USE, CameraState.ERROR_MAX_CAMERAS_IN_USE)
    }
}

@androidx.annotation.OptIn(ExperimentalCamera2Interop::class)
private fun ProcessCameraProvider.targetFpsRange(
    selector: CameraSelector,
    lens: CameraLens,
    policy: FrameRatePolicy,
): Range<Int>? {
    val offered =
        runCatching {
            selector
                .filter(availableCameraInfos)
                .firstNotNullOfOrNull {
                    Camera2CameraInfo.from(it).getCameraCharacteristic(
                        CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES,
                    )
                }.orEmpty()
                .map { it.lower to it.upper }
        }.getOrElse {
            Timber.w(it, "camera fps ranges could not be read")
            emptyList()
        }
    val chosen = policy.choose(offered)

    val shown = chosen?.let { "[${it.first}, ${it.second}]" }

    Timber.i("camera fps range: lens=%s range=%s from %d offered", lens, shown, offered.size)

    return chosen?.let { Range(it.first, it.second) }
}

@androidx.annotation.OptIn(ExperimentalCamera2Interop::class)
private fun Preview.Builder.withTargetFps(range: Range<Int>?): Preview.Builder {
    if (range != null) {
        Camera2Interop.Extender(this).setCaptureRequestOption(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, range)
    }

    return this
}

@androidx.annotation.OptIn(ExperimentalCamera2Interop::class)
private fun ImageAnalysis.Builder.withTargetFps(range: Range<Int>?): ImageAnalysis.Builder {
    if (range != null) {
        Camera2Interop.Extender(this).setCaptureRequestOption(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, range)
    }

    return this
}

private fun CameraLens.selector(): CameraSelector =
    when (this) {
        CameraLens.FRONT -> CameraSelector.DEFAULT_FRONT_CAMERA
        CameraLens.BACK -> CameraSelector.DEFAULT_BACK_CAMERA
    }

private fun CameraLens.other(): CameraLens = if (this == CameraLens.FRONT) CameraLens.BACK else CameraLens.FRONT
