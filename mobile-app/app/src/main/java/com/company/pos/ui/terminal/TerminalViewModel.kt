package com.company.pos.ui.terminal

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.data.settings.SettingsStore
import com.company.pos.domain.AmountInput
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.ClassicPaymentHook
import com.company.pos.domain.Currency
import com.company.pos.domain.KeypadKey
import com.company.pos.domain.Money
import com.company.pos.domain.StandardFlowPayment
import com.company.pos.domain.TerminalSettings
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import timber.log.Timber

/** Which screen the terminal shows. */
sealed interface TerminalScreen {
    data object AmountEntry : TerminalScreen

    data class Checkout(
        val amount: Money,
    ) : TerminalScreen

    /** The customer chose card, phone or QR: the terminal's standard payment flow continues. */
    data class ClassicPayment(
        val amount: Money,
    ) : TerminalScreen
}

@Immutable
data class TerminalUiState(
    val settings: TerminalSettings = TerminalSettings(),
    val input: AmountInput = AmountInput(),
    val screen: TerminalScreen = TerminalScreen.AmountEntry,
) {
    val amount: Money
        get() = input.toMoney(settings.currency)

    val canCharge: Boolean
        get() = !amount.isZero
}

/** The cashier side of the terminal: amount entry, preferences and screen flow. */
class TerminalViewModel(
    private val settingsStore: SettingsStore,
    private val classicPayment: ClassicPaymentHook = StandardFlowPayment(),
) : ViewModel() {
    private val input = MutableStateFlow(AmountInput())
    private val screen = MutableStateFlow<TerminalScreen>(TerminalScreen.AmountEntry)

    val state: StateFlow<TerminalUiState> =
        combine(settingsStore.settings, input, screen, ::TerminalUiState)
            .stateIn(viewModelScope, SharingStarted.Eagerly, TerminalUiState(settings = settingsStore.settings.value))

    fun onKey(key: KeypadKey) {
        input.update { it.press(key) }
    }

    fun selectCurrency(currency: Currency) {
        settingsStore.update { it.copy(currency = currency) }
    }

    fun selectLanguage(language: AppLanguage) {
        settingsStore.update { it.copy(language = language) }
    }

    fun setSoundEnabled(enabled: Boolean) {
        settingsStore.update { it.copy(soundEnabled = enabled) }
    }

    fun selectCameraLens(lens: CameraLens) {
        settingsStore.update { it.copy(cameraLens = lens) }
    }

    fun setFaceFrameVisible(visible: Boolean) {
        settingsStore.update { it.copy(showFaceFrame = visible) }
    }

    /** Opens the face checkout for the entered amount; ignored while the amount is zero. */
    fun charge() {
        val current = TerminalUiState(settingsStore.settings.value, input.value, screen.value)

        if (!current.canCharge || current.screen != TerminalScreen.AmountEntry) {
            return
        }

        Timber.i("charge requested: amount=%d %s", current.amount.minor, current.amount.currency.code)
        screen.value = TerminalScreen.Checkout(current.amount)
    }

    /** Back to amount entry; a paid sale clears the amount, a failed one keeps it for a retry. */
    fun onCheckoutClosed(paid: Boolean) {
        Timber.i("checkout closed: paid=%s", paid)

        if (paid) {
            input.value = AmountInput()
        }

        screen.value = TerminalScreen.AmountEntry
    }

    /** Leaves the face checkout for the classic payment methods; the amount is kept. */
    fun onPayAnotherWay() {
        val checkout = screen.value as? TerminalScreen.Checkout ?: return

        Timber.i("classic payment chosen: amount=%d %s", checkout.amount.minor, checkout.amount.currency.code)
        classicPayment.onClassicPaymentRequested(checkout.amount)
        screen.value = TerminalScreen.ClassicPayment(checkout.amount)
    }

    /** Back to amount entry from the classic payment notice. */
    fun onClassicPaymentDismissed() {
        screen.value = TerminalScreen.AmountEntry
    }
}
