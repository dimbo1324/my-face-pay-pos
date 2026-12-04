package com.company.pos.data.device

import java.util.Locale

/** The size, rotation and crop CameraX settled on for one use case. */
data class ChosenStream(
    val width: Int,
    val height: Int,
    val rotationDegrees: Int,
    val cropLeft: Int,
    val cropTop: Int,
    val cropRight: Int,
    val cropBottom: Int,
) {
    fun describe(): String = "${width}x$height rot=$rotationDegrees crop=$cropLeft,$cropTop,$cropRight,$cropBottom"
}

/** What CameraX bound: the lens, the camera and the streams of the preview and the analysis. */
data class BoundCamera(
    val lens: String,
    val fellBack: Boolean,
    val cameraId: String?,
    val preview: ChosenStream?,
    val analysis: ChosenStream?,
    val analysisFormat: String,
)

/** What the camera hardware offers, read through Camera2; only sizes, levels and rates. */
data class CameraCapabilities(
    val cameraId: String,
    val hardwareLevel: String,
    val yuvSizes: List<Pair<Int, Int>>,
    val fpsRanges: List<Pair<Int, Int>>,
)

/** Turns the camera facts into the two log lines of a binding. */
class CameraBindingReport {
    fun boundLine(bound: BoundCamera): String =
        "camera bound: lens=%s fallback=%s id=%s preview=%s analysis=%s format=%s".format(
            Locale.ROOT,
            bound.lens,
            bound.fellBack,
            bound.cameraId ?: UNKNOWN,
            bound.preview?.describe() ?: UNKNOWN,
            bound.analysis?.describe() ?: UNKNOWN,
            bound.analysisFormat,
        )

    fun capabilitiesLine(capabilities: CameraCapabilities): String {
        val sizes = capabilities.yuvSizes.joinToString(",") { "${it.first}x${it.second}" }
        val rates = capabilities.fpsRanges.joinToString(",") { "${it.first}-${it.second}" }
        val hasVga = capabilities.yuvSizes.contains(VGA)

        return "camera capabilities: id=${capabilities.cameraId} level=${capabilities.hardwareLevel} " +
            "yuv_640x480=$hasVga yuv_sizes=[$sizes] ae_fps=[$rates]"
    }

    private companion object {
        const val UNKNOWN = "unknown"
        val VGA = 640 to 480
    }
}
