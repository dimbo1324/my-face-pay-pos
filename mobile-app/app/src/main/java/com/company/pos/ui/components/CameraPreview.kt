package com.company.pos.ui.components

import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import androidx.camera.core.ImageProxy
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
import com.company.pos.data.device.CameraBindingLogger
import com.company.pos.data.device.FrameStallDetector
import com.company.pos.data.device.PreferencesCameraStreamQuirks
import com.company.pos.domain.CameraLens
import com.company.pos.domain.SystemMonotonicClock
import java.util.concurrent.Executors
import timber.log.Timber

/**
 * CameraX preview plus throttled analysis at 640×480, bound to the lifecycle. The picture shows
 * the whole camera frame, fitted into the screen without cropping, so a head at arm's length
 * stays whole inside the face oval; [com.company.pos.ui.payment.toView] maps faces the same way.
 * The selected
 * [lens] is used first; if the terminal lacks it, the other one is tried. A camera that cannot
 * run both streams is switched to analysis alone, see [CameraPreviewBinder].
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
    val bindingLogger = remember { CameraBindingLogger(context) }
    val quirks = remember { PreferencesCameraStreamQuirks(context) }
    val previewView = remember { PreviewView(context).apply { scaleType = PreviewView.ScaleType.FIT_CENTER } }
    val displayView = remember { ImageView(context).apply { scaleType = ImageView.ScaleType.FIT_CENTER } }
    val container =
        remember {
            FrameLayout(context).apply {
                val fill = ViewGroup.LayoutParams.MATCH_PARENT

                addView(previewView, FrameLayout.LayoutParams(fill, fill))
                addView(displayView, FrameLayout.LayoutParams(fill, fill))
            }
        }

    DisposableEffect(lifecycleOwner, lens) {
        val clock = SystemMonotonicClock()
        val binder =
            CameraPreviewBinder(
                lifecycleOwner = lifecycleOwner,
                previewView = previewView,
                displayView = displayView,
                frameSink = CameraPreviewFrameSink(displayView, clock),
                analysisExecutor = analysisExecutor,
                onFrameAvailable = onFrameAvailable,
                quirks = quirks,
                bindingLogger = bindingLogger,
                stallDetector = FrameStallDetector(clock),
            )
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

            binder.bind(provider, lens)
        }, ContextCompat.getMainExecutor(context))

        onDispose {
            disposed = true

            // Not ready yet means nothing was bound; waiting for it here would block the main thread.
            binder.release(if (providerFuture.isDone) runCatching { providerFuture.get() }.getOrNull() else null)
        }
    }

    DisposableEffect(Unit) {
        onDispose { analysisExecutor.shutdown() }
    }

    AndroidView(factory = { container }, modifier = modifier.fillMaxSize())
}
