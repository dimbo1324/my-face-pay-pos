package com.company.pos.ui.terminal

import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.Currency
import com.company.pos.domain.KeypadKey
import com.company.pos.domain.Money
import com.company.pos.testing.InMemorySettingsStore
import com.company.pos.testing.MainDispatcherRule
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class TerminalViewModelTest {
    @get:Rule
    val main = MainDispatcherRule(UnconfinedTestDispatcher())

    private val store = InMemorySettingsStore()
    private val viewModel by lazy { TerminalViewModel(store) }

    private fun type(vararg digits: Int) = digits.forEach { viewModel.onKey(KeypadKey.Digit(it)) }

    @Test
    fun `starts on amount entry with a zero amount that cannot be charged`() {
        val state = viewModel.state.value

        assertEquals(TerminalScreen.AmountEntry, state.screen)
        assertEquals(Money.zero(Currency.UYU), state.amount)
        assertFalse(state.canCharge)
    }

    @Test
    fun `keypad input builds the amount in the selected currency`() {
        type(4, 5, 0, 0)
        viewModel.selectCurrency(Currency.USD)

        assertEquals(Money(4_500, Currency.USD), viewModel.state.value.amount)
        assertEquals(Currency.USD, store.settings.value.currency)
    }

    @Test
    fun `charging a zero amount does nothing`() {
        viewModel.charge()

        assertEquals(TerminalScreen.AmountEntry, viewModel.state.value.screen)
    }

    @Test
    fun `charging opens the checkout once`() {
        type(9, 9)
        viewModel.charge()
        viewModel.onKey(KeypadKey.Digit(1))
        viewModel.charge()

        assertEquals(TerminalScreen.Checkout(Money(99, Currency.UYU)), viewModel.state.value.screen)
    }

    @Test
    fun `a paid checkout clears the amount, an unpaid one keeps it`() {
        type(1, 2)
        viewModel.charge()
        viewModel.onCheckoutClosed(paid = false)

        assertEquals(TerminalScreen.AmountEntry, viewModel.state.value.screen)
        assertEquals(12L, viewModel.state.value.amount.minor)

        viewModel.charge()
        viewModel.onCheckoutClosed(paid = true)

        assertEquals(0L, viewModel.state.value.amount.minor)
    }

    @Test
    fun `preferences are written to the settings store`() {
        viewModel.selectLanguage(AppLanguage.RUSSIAN)
        viewModel.setSoundEnabled(false)
        viewModel.selectCameraLens(CameraLens.BACK)
        viewModel.setFaceFrameVisible(true)

        val settings = viewModel.state.value.settings

        assertEquals(AppLanguage.RUSSIAN, settings.language)
        assertFalse(settings.soundEnabled)
        assertEquals(CameraLens.BACK, settings.cameraLens)
        assertTrue(settings.showFaceFrame)
    }
}
