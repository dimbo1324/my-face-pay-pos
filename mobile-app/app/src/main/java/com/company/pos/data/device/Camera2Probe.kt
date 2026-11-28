package com.company.pos.data.device

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import androidx.core.content.ContextCompat
import com.company.pos.domain.CameraLens
import com.company.pos.domain.readiness.CameraCheck
import com.company.pos.domain.readiness.CameraFailure
import com.company.pos.domain.readiness.CameraProbe
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine
import timber.log.Timber

/**
 * Opens the camera the checkout uses and closes it at once, through Camera2 on a thread of its
 * own: that proves the driver answers and no other app holds the camera. No capture session is
 * started, so no frame exists. Cancelling the check closes a camera that opens afterwards.
 */
class Camera2Probe(
    context: Context,
) : CameraProbe {
    private val context = context.applicationContext

    override suspend fun check(lens: CameraLens): CameraCheck {
        if (ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return CameraCheck.PermissionMissing
        }

        val manager = context.getSystemService(CameraManager::class.java) ?: return CameraCheck.NotFound
        val id =
            try {
                manager.cameraIdList.firstOrNull {
                    manager.getCameraCharacteristics(it).get(CameraCharacteristics.LENS_FACING) == facing(lens)
                }
            } catch (error: CameraAccessException) {
                Timber.w("camera check: the camera list is unavailable, reason=%d", error.reason)
                return CameraCheck.Failed(accessFailure(error.reason))
            } ?: return CameraCheck.NotFound

        val thread = HandlerThread(THREAD_NAME).apply { start() }

        return try {
            open(manager, id, Handler(thread.looper))
        } finally {
            thread.quitSafely()
        }
    }

    @SuppressLint("MissingPermission") // Checked at the top of check(); a revocation since is caught.
    private suspend fun open(
        manager: CameraManager,
        id: String,
        handler: Handler,
    ): CameraCheck =
        suspendCancellableCoroutine { continuation ->
            val started = SystemClock.elapsedRealtime()
            val finish = { result: CameraCheck ->
                if (continuation.isActive) {
                    continuation.resume(result)
                }
            }
            val callback =
                object : CameraDevice.StateCallback() {
                    override fun onOpened(camera: CameraDevice) {
                        camera.close()
                        finish(CameraCheck.Opened(SystemClock.elapsedRealtime() - started))
                    }

                    override fun onDisconnected(camera: CameraDevice) {
                        camera.close()
                        finish(CameraCheck.Failed(CameraFailure.DISCONNECTED))
                    }

                    override fun onError(
                        camera: CameraDevice,
                        error: Int,
                    ) {
                        camera.close()
                        Timber.w("camera check: the camera reported error %d", error)
                        finish(CameraCheck.Failed(deviceFailure(error)))
                    }
                }

            try {
                manager.openCamera(id, callback, handler)
            } catch (error: CameraAccessException) {
                Timber.w("camera check: the camera cannot be opened, reason=%d", error.reason)
                finish(CameraCheck.Failed(accessFailure(error.reason)))
            } catch (error: SecurityException) {
                finish(CameraCheck.PermissionMissing)
            } catch (error: IllegalArgumentException) {
                finish(CameraCheck.NotFound)
            }
        }

    companion object {
        private const val THREAD_NAME = "readiness-camera"

        fun facing(lens: CameraLens): Int =
            when (lens) {
                CameraLens.FRONT -> CameraCharacteristics.LENS_FACING_FRONT
                CameraLens.BACK -> CameraCharacteristics.LENS_FACING_BACK
            }

        fun deviceFailure(error: Int): CameraFailure =
            when (error) {
                CameraDevice.StateCallback.ERROR_CAMERA_IN_USE,
                CameraDevice.StateCallback.ERROR_MAX_CAMERAS_IN_USE,
                -> CameraFailure.IN_USE

                CameraDevice.StateCallback.ERROR_CAMERA_DISABLED -> CameraFailure.DISABLED

                CameraDevice.StateCallback.ERROR_CAMERA_DEVICE,
                CameraDevice.StateCallback.ERROR_CAMERA_SERVICE,
                -> CameraFailure.DEVICE_ERROR

                else -> CameraFailure.OTHER
            }

        fun accessFailure(reason: Int): CameraFailure =
            when (reason) {
                CameraAccessException.CAMERA_IN_USE, CameraAccessException.MAX_CAMERAS_IN_USE -> CameraFailure.IN_USE
                CameraAccessException.CAMERA_DISABLED -> CameraFailure.DISABLED
                CameraAccessException.CAMERA_DISCONNECTED -> CameraFailure.DISCONNECTED
                CameraAccessException.CAMERA_ERROR -> CameraFailure.DEVICE_ERROR
                else -> CameraFailure.OTHER
            }
    }
}
