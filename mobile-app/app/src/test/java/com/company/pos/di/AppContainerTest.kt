package com.company.pos.di

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.data.repository.BiometricRepositoryImpl
import com.company.pos.data.repository.FakeBiometricRepository
import com.company.pos.domain.TerminalSettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class AppContainerTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()

    private fun config(fake: Boolean) =
        AppConfig("https://gateway.test/", "POS-1", "M-1", useFakeBackend = fake, isDebug = true, versionName = "1.0")

    @Test
    fun `debug builds may use the demo backend`() {
        val container = AppContainer(context, config(fake = true))

        assertTrue(container.biometricRepository is FakeBiometricRepository)
        assertSame(container.biometricRepository, container.biometricRepository)
    }

    @Test
    fun `the real backend is wired when the demo backend is off`() {
        assertTrue(AppContainer(context, config(fake = false)).biometricRepository is BiometricRepositoryImpl)
    }

    @Test
    fun `settings come from shared preferences`() {
        assertEquals(TerminalSettings(), AppContainer(context, config(fake = true)).settingsStore.settings.value)
    }

    @Test(expected = IllegalArgumentException::class)
    fun `a release build can never ship the demo backend`() {
        AppConfig("https://gateway.test/", "POS-1", "M-1", useFakeBackend = true, isDebug = false, versionName = "1.0")
    }

    @Test
    fun `build config values are read`() {
        val fromBuild = AppConfig.fromBuildConfig()

        assertTrue(fromBuild.backendUrl.startsWith("https://"))
        assertTrue(fromBuild.isDebug)
    }
}
