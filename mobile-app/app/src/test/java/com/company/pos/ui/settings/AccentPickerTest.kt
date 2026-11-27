package com.company.pos.ui.settings

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.TerminalSettings
import com.company.pos.domain.ThemeMode
import com.company.pos.testing.RecordingFeedbackPlayer
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class AccentPickerTest {
    @get:Rule
    val compose = createComposeRule()

    private fun show(
        mode: ThemeMode,
        selected: AccentPalette,
        onSelect: (AccentPalette) -> Unit,
    ) {
        compose.setContent {
            TerminalTestHost(AppLanguage.ENGLISH, RecordingFeedbackPlayer(), mode, selected) {
                AccentPicker(mode, selected, onSelect)
            }
        }
    }

    @Test
    fun `all seven palettes are offered and the current one is selected`() {
        show(ThemeMode.DARK, AccentPalette.GREEN_YELLOW) {}

        for (palette in AccentPalette.entries) {
            val pill = compose.onNodeWithTag("accent-${palette.name.lowercase()}")

            if (palette == AccentPalette.GREEN_YELLOW) pill.assertIsSelected() else pill.assertIsNotSelected()
        }
    }

    @Test
    fun `choosing a palette reports it`() {
        val chosen = mutableListOf<AccentPalette>()

        show(ThemeMode.LIGHT, AccentPalette.BLUE) { chosen += it }
        compose.onNodeWithTag("accent-blue_yellow").performClick()

        assertEquals(listOf(AccentPalette.BLUE_YELLOW), chosen)
    }

    @Test
    fun `the settings sheet shows the theme controls and changes apply immediately`() {
        var settings by mutableStateOf(TerminalSettings(language = AppLanguage.ENGLISH))

        compose.setContent {
            TerminalTestHost(AppLanguage.ENGLISH, RecordingFeedbackPlayer(), settings.themeMode, settings.accent) {
                SettingsSheet(
                    settings = settings,
                    versionName = "test",
                    diagnostics = false,
                    actions =
                        SettingsActions(
                            onLanguage = {},
                            onCurrency = {},
                            onSound = {},
                            onCameraLens = {},
                            onFaceFrame = {},
                            onDismiss = {},
                            onThemeMode = { settings = settings.copy(themeMode = it) },
                            onAccent = { settings = settings.copy(accent = it) },
                        ),
                )
            }
        }

        compose.onNodeWithTag("accent-green").performClick()

        assertEquals(AccentPalette.GREEN, settings.accent)
        compose.onNodeWithTag("accent-green").assertIsSelected()
    }
}
