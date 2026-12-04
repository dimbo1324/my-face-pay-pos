package com.company.pos.data.device

import android.app.Application
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PreferencesCameraStreamQuirksTest {
    private val app = ApplicationProvider.getApplicationContext<Application>()

    @Test
    fun `a camera nobody remembered needs no quirk`() {
        assertFalse(PreferencesCameraStreamQuirks(app).needsSingleStream("unseen"))
    }

    @Test
    fun `a remembered camera is read back, by a new store too, and only that camera`() {
        PreferencesCameraStreamQuirks(app).rememberSingleStream("1")

        val reread = PreferencesCameraStreamQuirks(app)

        assertTrue(reread.needsSingleStream("1"))
        assertFalse(reread.needsSingleStream("0"))
    }
}
