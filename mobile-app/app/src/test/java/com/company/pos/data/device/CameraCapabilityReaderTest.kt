package com.company.pos.data.device

import android.app.Application
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.util.Range
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Shadows.shadowOf
import org.robolectric.shadows.ShadowCameraCharacteristics

@RunWith(AndroidJUnit4::class)
class CameraCapabilityReaderTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun `a known camera gives its level and frame rates`() {
        val characteristics = ShadowCameraCharacteristics.newCameraCharacteristics()

        shadowOf(characteristics).set(
            CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL,
            CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_LIMITED,
        )
        shadowOf(characteristics).set(
            CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES,
            arrayOf(Range(15, 15), Range(15, 30)),
        )
        shadowOf(app.getSystemService(CameraManager::class.java)).addCamera("1", characteristics)

        val capabilities = CameraCapabilityReader(app).read("1")

        assertEquals(CameraCapabilities("1", "LIMITED", emptyList(), listOf(15 to 15, 15 to 30)), capabilities)
    }

    @Test
    fun `a camera Camera2 does not know gives nothing`() {
        assertNull(CameraCapabilityReader(app).read("7"))
    }

    @Test
    fun `every hardware level has a name, an unknown one says so`() {
        val names =
            listOf(
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_LEGACY,
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_LIMITED,
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_FULL,
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_3,
                CameraCharacteristics.INFO_SUPPORTED_HARDWARE_LEVEL_EXTERNAL,
                null,
                42,
            ).map(CameraCapabilityReader::levelName)

        assertEquals(listOf("LEGACY", "LIMITED", "FULL", "LEVEL_3", "EXTERNAL", "unknown", "other(42)"), names)
    }
}
