package com.company.pos.data.settings

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.Currency
import com.company.pos.domain.TerminalSettings
import com.company.pos.domain.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class SharedPreferencesSettingsStoreTest {
    private val preferences =
        ApplicationProvider
            .getApplicationContext<Context>()
            .getSharedPreferences("settings-test", Context.MODE_PRIVATE)
            .also { it.edit().clear().commit() }

    @Test
    fun `an empty store yields the defaults`() {
        assertEquals(TerminalSettings(), SharedPreferencesSettingsStore(preferences).settings.value)
    }

    @Test
    fun `updates are observable and survive a restart`() {
        val store = SharedPreferencesSettingsStore(preferences)
        val changed =
            TerminalSettings(
                AppLanguage.ENGLISH,
                Currency.USD,
                soundEnabled = false,
                voicePrompt = false,
                cameraLens = CameraLens.BACK,
                showFaceFrame = true,
                smileRequired = false,
                smileSensitivity = com.company.pos.domain.SmileSensitivity.LOW,
                themeMode = ThemeMode.LIGHT,
                accent = AccentPalette.BLUE_YELLOW,
                showExchangeHint = false,
            )

        store.update { changed }

        assertEquals(changed, store.settings.value)
        assertEquals(changed, SharedPreferencesSettingsStore(preferences).settings.value)
    }

    @Test
    fun `an unknown stored theme falls back to the StreamPay night`() {
        preferences
            .edit()
            .putString("theme_mode", "SEPIA")
            .putString("accent", "RED")
            .commit()

        val settings = SharedPreferencesSettingsStore(preferences).settings.value

        assertEquals(ThemeMode.DARK, settings.themeMode)
        assertEquals(AccentPalette.STREAMPAY, settings.accent)
    }
}
