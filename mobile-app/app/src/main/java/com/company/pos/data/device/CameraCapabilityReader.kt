package com.company.pos.data.device

import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import timber.log.Timber

/** Reads what a camera can do through Camera2, without opening it; null when it cannot be read. */
class CameraCapabilityReader(
    context: Context,
) {
    private val context = context.applicationContext

    fun read(cameraId: String): CameraCapabilities? {
        val manager = context.getSystemService(CameraManager::class.java) ?: return null

        return try {
            val characteristics = manager.getCameraCharacteristics(cameraId)
            val sizes =
                characteristics
                    .get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
                    ?.getOutputSizes(ImageFormat.YUV_420_888)
                    .orEmpty()
                    .map { it.width to it.height }
            val rates =
                characteristics
                    .get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES)
                    .orEmpty()
                    .map { it.lower to it.upper }

            CameraCapabilities(
                cameraId = cameraId,
                hardwareLevel = levelName(characteristics.get(CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL)),
                yuvSizes = sizes,
                fpsRanges = rates,
            )
        } catch (error: CameraAccessException) {
            Timber.w("camera capabilities: id=%s unreadable, reason=%d", cameraId, error.reason)
            null
        } catch (error: IllegalArgumentException) {
            Timber.w("camera capabilities: id=%s unknown to Camera2", cameraId)
            null
        }
    }

    companion object {
        fun levelName(level: Int?): String =
            when (level) {
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_LEGACY -> "LEGACY"
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_LIMITED -> "LIMITED"
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_FULL -> "FULL"
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_3 -> "LEVEL_3"
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_EXTERNAL -> "EXTERNAL"
                null -> "unknown"
                else -> "other($level)"
            }
    }
}
