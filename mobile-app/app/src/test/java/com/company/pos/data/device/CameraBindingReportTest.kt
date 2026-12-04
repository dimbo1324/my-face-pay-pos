package com.company.pos.data.device

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CameraBindingReportTest {
    private val report = CameraBindingReport()
    private val stream = ChosenStream(640, 480, 270, 0, 0, 640, 480)

    @Test
    fun `the bound line names the lens, camera and both chosen streams`() {
        val line =
            report.boundLine(
                BoundCamera("FRONT", false, "1", stream, stream.copy(width = 1280, height = 720), "YUV_420_888"),
            )

        assertEquals(
            "camera bound: lens=FRONT fallback=false id=1 preview=640x480 rot=270 crop=0,0,640,480 " +
                "analysis=1280x720 rot=270 crop=0,0,640,480 format=YUV_420_888",
            line,
        )
    }

    @Test
    fun `an unknown stream or camera is said so`() {
        val line = report.boundLine(BoundCamera("BACK", true, null, null, null, "YUV_420_888"))

        assertTrue(line.contains("fallback=true id=unknown preview=unknown analysis=unknown"))
    }

    @Test
    fun `the capabilities line tells whether 640 by 480 exists`() {
        val with = CameraCapabilities("1", "LIMITED", listOf(1280 to 720, 640 to 480), listOf(15 to 15, 30 to 30))
        val without = with.copy(yuvSizes = listOf(1280 to 720))

        assertEquals(
            "camera capabilities: id=1 level=LIMITED yuv_640x480=true yuv_sizes=[1280x720,640x480] ae_fps=[15-15,30-30]",
            report.capabilitiesLine(with),
        )
        assertTrue(report.capabilitiesLine(without).contains("yuv_640x480=false"))
    }
}
