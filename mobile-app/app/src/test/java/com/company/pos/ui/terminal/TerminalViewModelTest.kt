package com.company.pos.ui.terminal

import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.Currency
import com.company.pos.domain.KeypadKey
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.SmileCheck
import com.company.pos.testing.InMemoryPendingPaymentStore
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
    private val pendingStore = InMemoryPendingPaymentStore()
    private val viewModel by lazy { TerminalViewModel(store, pendingStore) }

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
        viewModel.setVoicePrompt(false)
        viewModel.selectCameraLens(CameraLens.BACK)
        viewModel.setFaceFrameVisible(true)

        val settings = viewModel.state.value.settings

        assertEquals(AppLanguage.RUSSIAN, settings.language)
        assertFalse(settings.soundEnabled)
        assertFalse(settings.voicePrompt)
        assertEquals(CameraLens.BACK, settings.cameraLens)
        assertTrue(settings.showFaceFrame)
    }

    @Test
    fun `the smile hold and the payment flow are written to the store`() {
        viewModel.selectSmileHoldSeconds(3)
        viewModel.selectPaymentFlow(PaymentFlow.TWO_STEP)

        assertEquals(3, store.settings.value.smileHoldSeconds)
        assertEquals(PaymentFlow.TWO_STEP, store.settings.value.paymentFlow)
    }

    @Test
    fun `the detector input is written to the store and an unknown size falls back to 320`() {
        viewModel.selectDetectorInputSize(640)

        assertEquals(640, store.settings.value.detectorInputSize)

        viewModel.selectDetectorInputSize(480)

        assertEquals(320, store.settings.value.detectorInputSize)
    }

    @Test
    fun `printing the demo receipt is switched in the store`() {
        viewModel.setPrintDemoReceipt(true)

        assertTrue(store.settings.value.printDemoReceipt)

        viewModel.setPrintDemoReceipt(false)

        assertFalse(store.settings.value.printDemoReceipt)
    }

    @Test
    fun `an out of range smile hold falls back to the default`() {
        viewModel.selectSmileHoldSeconds(9)

        assertEquals(SmileCheck.DEFAULT_HOLD_SECONDS, store.settings.value.smileHoldSeconds)
    }

    @Test
    fun `an unresolved sale is reopened as soon as the terminal starts`() {
        val unresolved = unresolvedSale()
        val restarted = TerminalViewModel(store, InMemoryPendingPaymentStore(unresolved))

        assertEquals(TerminalScreen.Checkout(unresolved.amount, unresolved), restarted.state.value.screen)
    }

    @Test
    fun `charging while a sale is unresolved resumes it instead of starting another`() {
        val unresolved = unresolvedSale()
        val restarted = TerminalViewModel(store, InMemoryPendingPaymentStore(unresolved))

        restarted.onCheckoutClosed(paid = false)
        restarted.onKey(KeypadKey.Digit(5))
        restarted.charge()

        assertEquals(TerminalScreen.Checkout(unresolved.amount, unresolved), restarted.state.value.screen)
    }

    @Test
    fun `an unresolved sale opens even when no amount is typed`() {
        val unresolved = unresolvedSale()
        val restarted = TerminalViewModel(store, InMemoryPendingPaymentStore(unresolved))

        restarted.onCheckoutClosed(paid = false)
        restarted.charge()

        assertEquals(TerminalScreen.Checkout(unresolved.amount, unresolved), restarted.state.value.screen)
    }

    @Test
    fun `without an unresolved sale the checkout is a new one`() {
        type(3)
        viewModel.charge()

        assertEquals(null, (viewModel.state.value.screen as TerminalScreen.Checkout).resuming)
    }

    private fun unresolvedSale() =
        PendingPayment(SaleRequest("sale-1", "identification-1", Money(9_900, Currency.USD)), 1_800_000_000L)
}
