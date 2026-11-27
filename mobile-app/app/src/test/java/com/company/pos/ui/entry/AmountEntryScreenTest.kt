package com.company.pos.ui.entry

import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.AmountInput
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.KeypadKey
import com.company.pos.domain.TerminalSettings
import com.company.pos.testing.RecordingFeedbackPlayer
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import com.company.pos.ui.feedback.Cue
import com.company.pos.ui.terminal.TerminalUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class AmountEntryScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val keys = mutableListOf<KeypadKey>()
    private val currencies = mutableListOf<Currency>()
    private var settingsOpened = 0
    private var charged = 0
    private val feedback = RecordingFeedbackPlayer()

    private fun show(
        minor: Long,
        language: AppLanguage = AppLanguage.SPANISH_UY,
        currency: Currency = Currency.UYU,
    ) {
        compose.setContent {
            TerminalTestHost(language, feedback) {
                AmountEntryScreen(
                    state =
                        TerminalUiState(
                            settings = TerminalSettings(language = language, currency = currency),
                            input = AmountInput(minor),
                        ),
                    onKey = { keys += it },
                    onCurrencySelected = { currencies += it },
                    onSettingsRequested = { settingsOpened++ },
                    onCharge = { charged++ },
                )
            }
        }
    }

    @Test
    fun `shows the Spanish screen with a disabled charge button at zero`() {
        show(0)

        compose.onNodeWithText("Cobrar con rostro").assertExists()
        compose.onNodeWithContentDescription("$ 0,00").assertExists()
        compose.onNodeWithTag("charge").assertIsNotEnabled()
    }

    @Test
    fun `keypad keys report presses and play a tap`() {
        show(0)

        listOf("1", "2", "00", "0").forEach { compose.onNodeWithTag("key-$it").performClick() }
        compose.onNodeWithContentDescription("Borrar último dígito").performClick()

        assertEquals(
            listOf(
                KeypadKey.Digit(1),
                KeypadKey.Digit(2),
                KeypadKey.DoubleZero,
                KeypadKey.Digit(0),
                KeypadKey.Backspace,
            ),
            keys,
        )
        assertTrue(feedback.played.all { it == Cue.TAP } && feedback.played.size == 5)
    }

    @Test
    fun `long press on backspace clears the amount`() {
        show(1_234)

        compose.onNodeWithTag("key-back").performTouchInput { longClick() }

        assertEquals(listOf<KeypadKey>(KeypadKey.Clear), keys)
    }

    @Test
    fun `a non-zero amount can be charged`() {
        show(125_050, currency = Currency.USD)

        compose.onNodeWithContentDescription("US$ 1.250,50").assertExists()
        compose.onNodeWithTag("charge").assertIsEnabled().performClick()

        assertEquals(1, charged)
    }

    @Test
    fun `the currency chip wraps from the last currency to the first`() {
        show(100, currency = Currency.entries.last())

        compose.onNodeWithTag("currency-switcher").performClick()

        assertEquals(listOf(Currency.entries.first()), currencies)
    }

    @Test
    fun `the conventional unit is shown by its local name, not by its code`() {
        show(100, currency = Currency.XXX)

        compose.onNodeWithText("u.c.").assertExists()
        compose.onNodeWithText("XXX").assertDoesNotExist()
    }

    @Test
    fun `the currency chip toggles and settings open`() {
        show(100)

        compose.onNodeWithTag("currency-switcher").performClick()
        compose.onNodeWithTag("open-settings").performClick()

        assertEquals(listOf(Currency.entries[1]), currencies)
        assertEquals(1, settingsOpened)
    }

    @Test
    fun `English and Russian use their own words and number style`() {
        show(125_050, language = AppLanguage.ENGLISH)

        compose.onNodeWithText("Charge with face").assertExists()
        compose.onNodeWithContentDescription("$ 1,250.50").assertExists()
    }

    @Test
    fun `Russian labels are shown when Russian is selected`() {
        show(0, language = AppLanguage.RUSSIAN)

        compose.onNodeWithText("Оплатить лицом").assertExists()
    }

    @Test
    fun `the amount stands on the Uruguayan flag with Uruguayan Spanish and the peso`() {
        show(0, AppLanguage.SPANISH_UY, Currency.UYU)

        compose.onNodeWithTag("uruguay-flag").assertExists()
        compose.onNodeWithTag("amount").assertExists()
        compose.onNodeWithTag("brand-logo").assertExists()
        compose.onNodeWithTag("uruguay-sun").assertExists()
    }

    @Test
    fun `no flag with another language or another currency`() {
        show(0, AppLanguage.ENGLISH, Currency.UYU)
        compose.onNodeWithTag("uruguay-flag").assertDoesNotExist()
        compose.onNodeWithTag("uruguay-sun").assertDoesNotExist()
    }

    @Test
    fun `no flag with the peso replaced by the dollar`() {
        show(0, AppLanguage.SPANISH_UY, Currency.USD)

        compose.onNodeWithTag("uruguay-flag").assertDoesNotExist()
    }
}
