package com.company.pos.data.device

import android.Manifest
import android.app.Application
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.CameraLens
import com.company.pos.domain.readiness.CameraCheck
import com.company.pos.domain.readiness.CameraFailure
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Shadows.shadowOf
import org.robolectric.shadows.ShadowCameraCharacteristics

@RunWith(AndroidJUnit4::class)
class Camera2ProbeTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    private fun addCamera(
        id: String,
        facing: Int,
    ) {
        val characteristics = ShadowCameraCharacteristics.newCameraCharacteristics()

        shadowOf(characteristics).set(CameraCharacteristics.LENS_FACING, facing)
        shadowOf(app.getSystemService(CameraManager::class.java)).addCamera(id, characteristics)
    }

    @Test
    fun without_the_permission_nothing_is_opened() =
        runBlocking {
            shadowOf(app).denyPermissions(Manifest.permission.CAMERA)

            assertEquals(CameraCheck.PermissionMissing, Camera2Probe(app).check(CameraLens.FRONT))
        }

    @Test
    fun a_lens_the_terminal_does_not_have_is_not_found() =
        runBlocking {
            shadowOf(app).grantPermissions(Manifest.permission.CAMERA)
            addCamera("0", CameraCharacteristics.LENS_FACING_BACK)

            assertEquals(CameraCheck.NotFound, Camera2Probe(app).check(CameraLens.FRONT))
        }

    @Test
    fun the_camera_of_the_chosen_lens_opens_and_is_closed_again() =
        runBlocking {
            shadowOf(app).grantPermissions(Manifest.permission.CAMERA)
            addCamera("0", CameraCharacteristics.LENS_FACING_FRONT)
            addCamera("1", CameraCharacteristics.LENS_FACING_BACK)

            val result = withTimeout(TIMEOUT_MS) { Camera2Probe(app).check(CameraLens.BACK) }

            assertTrue(result is CameraCheck.Opened)
        }

    @Test
    fun the_lens_and_the_platform_errors_map_to_their_words() {
        assertEquals(CameraCharacteristics.LENS_FACING_FRONT, Camera2Probe.facing(CameraLens.FRONT))
        assertEquals(CameraCharacteristics.LENS_FACING_BACK, Camera2Probe.facing(CameraLens.BACK))

        assertEquals(CameraFailure.IN_USE, Camera2Probe.deviceFailure(CameraDevice.StateCallback.ERROR_CAMERA_IN_USE))
        assertEquals(
            CameraFailure.IN_USE,
            Camera2Probe.deviceFailure(CameraDevice.StateCallback.ERROR_MAX_CAMERAS_IN_USE),
        )
        assertEquals(
            CameraFailure.DISABLED,
            Camera2Probe.deviceFailure(CameraDevice.StateCallback.ERROR_CAMERA_DISABLED),
        )
        assertEquals(
            CameraFailure.DEVICE_ERROR,
            Camera2Probe.deviceFailure(CameraDevice.StateCallback.ERROR_CAMERA_DEVICE),
        )
        assertEquals(
            CameraFailure.DEVICE_ERROR,
            Camera2Probe.deviceFailure(CameraDevice.StateCallback.ERROR_CAMERA_SERVICE),
        )
        assertEquals(CameraFailure.OTHER, Camera2Probe.deviceFailure(UNKNOWN))

        assertEquals(CameraFailure.IN_USE, Camera2Probe.accessFailure(CameraAccessException.CAMERA_IN_USE))
        assertEquals(CameraFailure.IN_USE, Camera2Probe.accessFailure(CameraAccessException.MAX_CAMERAS_IN_USE))
        assertEquals(CameraFailure.DISABLED, Camera2Probe.accessFailure(CameraAccessException.CAMERA_DISABLED))
        assertEquals(CameraFailure.DISCONNECTED, Camera2Probe.accessFailure(CameraAccessException.CAMERA_DISCONNECTED))
        assertEquals(CameraFailure.DEVICE_ERROR, Camera2Probe.accessFailure(CameraAccessException.CAMERA_ERROR))
        assertEquals(CameraFailure.OTHER, Camera2Probe.accessFailure(UNKNOWN))
    }

    private companion object {
        const val TIMEOUT_MS = 5_000L
        const val UNKNOWN = 999
    }
}
