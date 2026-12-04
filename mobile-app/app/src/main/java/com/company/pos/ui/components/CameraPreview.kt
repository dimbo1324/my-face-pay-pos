package com.company.pos.ui.components

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CaptureRequest
import android.util.Range
import android.util.Size
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.camera2.interop.Camera2Interop
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.company.pos.ai.FrameAnalyzer
import com.company.pos.data.device.CameraBindingLogger
import com.company.pos.data.device.FrameRatePolicy
import com.company.pos.domain.CameraLens
import java.util.concurrent.Executors
import timber.log.Timber

/**
 * CameraX preview plus throttled analysis at 640×480, bound to the lifecycle. The selected
 * [lens] is used first; if the terminal lacks it, the other one is tried.
 */
@Composable
fun CameraPreview(
    lens: CameraLens,
    onFrameAvailable: (ImageProxy) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val analysisExecutor = remember { Executors.newSingleThreadExecutor { Thread(it, "camera-analysis") } }
    val frameRatePolicy = remember { FrameRatePolicy() }
    val bindingLogger = remember { CameraBindingLogger(context) }
    val previewView = remember { PreviewView(context).apply { scaleType = PreviewView.ScaleType.FILL_CENTER } }

    DisposableEffect(lifecycleOwner, lens) {
        val providerFuture = ProcessCameraProvider.getInstance(context)
        var disposed = false

        providerFuture.addListener({
            // The provider can arrive after the preview has left the screen; binding then would
            // run the camera with an analyser whose executor is already shut down.
            if (disposed) return@addListener

            val provider =
                runCatching { providerFuture.get() }.getOrElse {
                    Timber.e(it, "Camera provider initialization failed")
                    return@addListener
                }
            val resolution =
                ResolutionSelector
                    .Builder()
                    .setResolutionStrategy(
                        ResolutionStrategy(
                            Size(PREVIEW_WIDTH, PREVIEW_HEIGHT),
                            ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER,
                        ),
                    ).build()
            val buildUseCases = { selector: CameraSelector, bound: CameraLens ->
                val fps = provider.targetFpsRange(selector, bound, frameRatePolicy)
                val preview =
                    Preview
                        .Builder()
                        .setResolutionSelector(resolution)
                        .withTargetFps(fps)
                        .build()
                        .also { it.surfaceProvider = previewView.surfaceProvider }
                val analysis =
                    ImageAnalysis
                        .Builder()
                        .setResolutionSelector(resolution)
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .setOutputImageFormat(ImageAnalysis.OUTPUT_IMAGE_FORMAT_YUV_420_888)
                        .withTargetFps(fps)
                        .build()
                        .also { it.setAnalyzer(analysisExecutor, FrameAnalyzer(onFrameAvailable = onFrameAvailable)) }

                preview to analysis
            }
            val preferred = lens.selector()
            val fallback = lens.other().selector()

            provider.unbindAll()

            val logBound = {
                camera: Camera,
                bound: CameraLens,
                fellBack: Boolean,
                preview: Preview,
                analysis: ImageAnalysis,
                ->
                runCatching {
                    bindingLogger.logBound(camera, bound, fellBack, preview, analysis)?.let { id ->
                        analysisExecutor.execute { bindingLogger.logCapabilities(id) }
                    }
                }.onFailure { Timber.w(it, "camera binding facts could not be logged") }
            }

            runCatching {
                val (preview, analysis) = buildUseCases(preferred, lens)

                provider.bindToLifecycle(lifecycleOwner, preferred, preview, analysis).also {
                    logBound(it, lens, false, preview, analysis)
                }
            }.recoverCatching { error ->
                Timber.w(error, "camera %s unavailable, trying the other lens", lens)

                val (preview, analysis) = buildUseCases(fallback, lens.other())

                provider.bindToLifecycle(lifecycleOwner, fallback, preview, analysis).also {
                    logBound(it, lens.other(), true, preview, analysis)
                }
            }.onFailure { error -> Timber.e(error, "no camera could be bound") }
        }, ContextCompat.getMainExecutor(context))

        onDispose {
            disposed = true

            // Not ready yet means nothing was bound; waiting for it here would block the main thread.
            if (providerFuture.isDone) {
                runCatching { providerFuture.get().unbindAll() }.onFailure { Timber.w(it, "camera unbind failed") }
            }
        }
    }

    DisposableEffect(Unit) {
        onDispose { analysisExecutor.shutdown() }
    }

    AndroidView(factory = { previewView }, modifier = modifier.fillMaxSize())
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

private const val PREVIEW_WIDTH = 640
private const val PREVIEW_HEIGHT = 480
