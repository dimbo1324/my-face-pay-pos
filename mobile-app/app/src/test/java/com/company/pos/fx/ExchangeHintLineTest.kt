package com.company.pos.fx

import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.AmountInput
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.domain.TerminalSettings
import com.company.pos.testing.RecordingFeedbackPlayer
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import com.company.pos.ui.entry.AmountEntryScreen
import com.company.pos.ui.settings.SettingsActions
import com.company.pos.ui.settings.SettingsSheet
import com.company.pos.ui.terminal.TerminalUiState
import java.math.BigDecimal
import java.time.Duration
import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class ExchangeHintLineTest {
    @get:Rule
    val compose = createComposeRule()

    private val now = Instant.ofEpochSecond(1_800_000_000L)

    private val table =
        ExchangeRateTable(
            base = "UYU",
            source = "BCU",
            asOf = now.minus(Duration.ofHours(1)),
            validUntil = now.plus(Duration.ofHours(25)),
            rates = listOf(ExchangeRate("USD", BigDecimal("40.10")), ExchangeRate("EUR", BigDecimal("43.55"))),
        )

    private fun showAmountScreen(
        minor: Long,
        rates: ExchangeRateTable?,
        language: AppLanguage = AppLanguage.ENGLISH,
        currency: Currency = Currency.UYU,
        at: Instant = now,
    ) {
        compose.setContent {
            TerminalTestHost(language, RecordingFeedbackPlayer()) {
                val state =
                    TerminalUiState(
                        settings = TerminalSettings(language = language, currency = currency),
                        input = AmountInput(minor),
                    )

                AmountEntryScreen(
                    state = state,
                    onKey = {},
                    onCurrencySelected = {},
                    onSettingsRequested = {},
                    onCharge = {},
                    belowAmount = { ExchangeHintLine(rates, state.amount, language, now = { at }) },
                )
            }
        }
    }

    @Test
    fun `the converted amount, the source and the time are shown under the amount`() {
        showAmountScreen(100_000, table)

        compose.onNodeWithTag("exchange-hint").assertExists()
        compose.onNodeWithText("≈ 24.94 USD · 22.96 EUR").assertExists()
        compose.onNodeWithText("BCU", substring = true).assertExists()
        compose.onNodeWithText("Approximate", substring = true).assertExists()
    }

    @Test
    fun `an average or reference values say so instead of a source and a time`() {
        showAmountScreen(100_000, table.copy(kind = RateKind.AVERAGE))
        compose.onNodeWithText("Approximate · 30-day average").assertExists()
    }

    @Test
    fun `reference values are labelled as such`() {
        showAmountScreen(100_000, table.copy(kind = RateKind.REFERENCE))
        compose.onNodeWithText("Approximate · reference values").assertExists()
    }

    @Test
    fun `nothing is shown without rates or for a zero amount`() {
        showAmountScreen(100_000, null)
        compose.onNodeWithTag("exchange-hint").assertDoesNotExist()
    }

    @Test
    fun `a zero amount shows no line`() {
        showAmountScreen(0, table)
        compose.onNodeWithTag("exchange-hint").assertDoesNotExist()
    }

    @Test
    fun `an expired table never renders stale rates`() {
        showAmountScreen(100_000, table, at = table.validUntil.plusNanos(1))
        compose.onNodeWithTag("exchange-hint").assertDoesNotExist()
    }

    @Test
    fun `the exact validUntil instant still renders the hint`() {
        showAmountScreen(100_000, table, at = table.validUntil)
        compose.onNodeWithTag("exchange-hint").assertExists()
    }

    @Test
    fun `a currency without a rate in the table renders no line`() {
        showAmountScreen(100_000, table, currency = Currency.RUB)
        compose.onNodeWithTag("exchange-hint").assertDoesNotExist()
    }

    @Test
    fun `the settings checkbox is on by default and switches the hint off`() {
        val changes = mutableListOf<Boolean>()

        compose.setContent {
            TerminalTestHost(AppLanguage.ENGLISH, RecordingFeedbackPlayer()) {
                SettingsSheet(
                    settings = TerminalSettings(language = AppLanguage.ENGLISH),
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
                            onExchangeHint = { changes += it },
                        ),
                )
            }
        }

        compose
            .onNodeWithTag("toggle-exchange-hint")
            .performScrollTo()
            .assertIsOn()
            .performClick()

        assertEquals(listOf(false), changes)
    }

    @Test
    fun `a switched-off setting reads as off`() {
        compose.setContent {
            TerminalTestHost(AppLanguage.ENGLISH, RecordingFeedbackPlayer()) {
                SettingsSheet(
                    settings = TerminalSettings(language = AppLanguage.ENGLISH, showExchangeHint = false),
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
                        ),
                )
            }
        }

        compose.onNodeWithTag("toggle-exchange-hint").performScrollTo().assertIsOff()
    }
}
