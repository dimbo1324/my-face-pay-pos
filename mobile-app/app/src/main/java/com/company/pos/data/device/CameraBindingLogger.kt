package com.company.pos.data.device

import android.content.Context
import androidx.camera.camera2.interop.Camera2CameraInfo
import androidx.camera.camera2.interop.ExperimentalCamera2Interop
import androidx.camera.core.Camera
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.core.ResolutionInfo
import com.company.pos.domain.CameraLens
import timber.log.Timber

/**
 * Writes once per camera binding what CameraX really chose and what the camera hardware offers,
 * so a slow lens can be explained from the log: only ids, sizes, formats and rates.
 */
class CameraBindingLogger(
    context: Context,
    private val report: CameraBindingReport = CameraBindingReport(),
    private val reader: CameraCapabilityReader = CameraCapabilityReader(context),
) {
    @androidx.annotation.OptIn(ExperimentalCamera2Interop::class)
    fun logBound(
        camera: Camera,
        lens: CameraLens,
        fellBack: Boolean,
        preview: Preview?,
        analysis: ImageAnalysis,
    ): String? {
        val cameraId = runCatching { Camera2CameraInfo.from(camera.cameraInfo).cameraId }.getOrNull()
        val bound =
            BoundCamera(
                lens = lens.name,
                fellBack = fellBack,
                cameraId = cameraId,
                preview = streamOf(preview?.resolutionInfo),
                analysis = streamOf(analysis.resolutionInfo),
                analysisFormat = formatName(analysis.outputImageFormat),
            )

        Timber.i("%s", report.boundLine(bound))

        return cameraId
    }

    /** Reads the hardware facts of [cameraId]; call off the main thread. */
    fun logCapabilities(cameraId: String) {
        val capabilities = reader.read(cameraId)

        if (capabilities != null) Timber.i("%s", report.capabilitiesLine(capabilities))
    }

    private fun streamOf(info: ResolutionInfo?): ChosenStream? {
        if (info == null) return null

        val crop = info.cropRect

        return ChosenStream(
            width = info.resolution.width,
            height = info.resolution.height,
            rotationDegrees = info.rotationDegrees,
            cropLeft = crop.left,
            cropTop = crop.top,
            cropRight = crop.right,
            cropBottom = crop.bottom,
        )
    }

    private fun formatName(format: Int): String =
        when (format) {
            ImageAnalysis.OUTPUT_IMAGE_FORMAT_YUV_420_888 -> "YUV_420_888"
            ImageAnalysis.OUTPUT_IMAGE_FORMAT_RGBA_8888 -> "RGBA_8888"
            else -> "other($format)"
        }
}
