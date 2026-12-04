package com.company.pos.ui.terminal

import androidx.compose.runtime.Immutable
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.data.pending.PendingPaymentStore
import com.company.pos.data.settings.SettingsStore
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.AmountInput
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.ClassicPaymentHook
import com.company.pos.domain.Currency
import com.company.pos.domain.DetectorInput
import com.company.pos.domain.KeypadKey
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SmileSensitivity
import com.company.pos.domain.StandardFlowPayment
import com.company.pos.domain.TerminalSettings
import com.company.pos.domain.ThemeMode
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

    /** [resuming] is set when this checkout continues an unresolved sale instead of starting one. */
    data class Checkout(
        val amount: Money,
        val resuming: PendingPayment? = null,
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

/**
 * The cashier side of the terminal: amount entry, preferences and screen flow. While a sale is
 * unresolved in [pendingPayments] no new sale can start: the terminal opens that sale again.
 */
class TerminalViewModel(
    private val settingsStore: SettingsStore,
    private val pendingPayments: PendingPaymentStore,
    private val classicPayment: ClassicPaymentHook = StandardFlowPayment(),
) : ViewModel() {
    private val input = MutableStateFlow(AmountInput())
    private val screen = MutableStateFlow(startScreen())

    val state: StateFlow<TerminalUiState> =
        combine(settingsStore.settings, input, screen, ::TerminalUiState)
            .stateIn(
                viewModelScope,
                SharingStarted.Eagerly,
                TerminalUiState(settings = settingsStore.settings.value, screen = screen.value),
            )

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

    fun setVoicePrompt(enabled: Boolean) {
        settingsStore.update { it.copy(voicePrompt = enabled) }
    }

    fun selectCameraLens(lens: CameraLens) {
        settingsStore.update { it.copy(cameraLens = lens) }
    }

    fun setFaceFrameVisible(visible: Boolean) {
        settingsStore.update { it.copy(showFaceFrame = visible) }
    }

    fun setSmileRequired(required: Boolean) {
        settingsStore.update { it.copy(smileRequired = required) }
    }

    fun setExchangeHint(visible: Boolean) {
        settingsStore.update { it.copy(showExchangeHint = visible) }
    }

    fun selectThemeMode(mode: ThemeMode) {
        settingsStore.update { it.copy(themeMode = mode) }
    }

    fun selectAccent(accent: AccentPalette) {
        settingsStore.update { it.copy(accent = accent) }
    }

    fun selectSmileSensitivity(sensitivity: SmileSensitivity) {
        settingsStore.update { it.copy(smileSensitivity = sensitivity) }
    }

    fun selectSmileHoldSeconds(seconds: Int) {
        settingsStore.update { it.copy(smileHoldSeconds = SmileCheck.holdSecondsOrDefault(seconds)) }
    }

    fun selectPaymentFlow(flow: PaymentFlow) {
        settingsStore.update { it.copy(paymentFlow = flow) }
    }

    fun selectDetectorInputSize(size: Int) {
        settingsStore.update { it.copy(detectorInputSize = DetectorInput.sizeOrDefault(size)) }
    }

    fun setPrintDemoReceipt(enabled: Boolean) {
        settingsStore.update { it.copy(printDemoReceipt = enabled) }
    }

    /**
     * Opens the face checkout for the entered amount; ignored while the amount is zero. An
     * unresolved sale takes precedence: its checkout opens instead, with its own amount.
     */
    fun charge() {
        val current = TerminalUiState(settingsStore.settings.value, input.value, screen.value)

        if (current.screen != TerminalScreen.AmountEntry) {
            return
        }

        val unresolved = pendingPayments.pending.value

        if (unresolved != null) {
            Timber.w("charge requested with an unresolved sale, resuming it: request=%s", unresolved.request.requestId)
            screen.value = TerminalScreen.Checkout(unresolved.amount, unresolved)

            return
        }

        if (!current.canCharge) {
            return
        }

        Timber.i("charge requested: currency=%s", current.amount.currency.code)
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

        Timber.i("classic payment chosen: currency=%s", checkout.amount.currency.code)
        classicPayment.onClassicPaymentRequested(checkout.amount)
        screen.value = TerminalScreen.ClassicPayment(checkout.amount)
    }

    private fun startScreen(): TerminalScreen {
        val unresolved = pendingPayments.pending.value ?: return TerminalScreen.AmountEntry

        Timber.w("starting on an unresolved sale: request=%s", unresolved.request.requestId)

        return TerminalScreen.Checkout(unresolved.amount, unresolved)
    }

    /** Back to amount entry from the classic payment notice. */
    fun onClassicPaymentDismissed() {
        screen.value = TerminalScreen.AmountEntry
    }
}
