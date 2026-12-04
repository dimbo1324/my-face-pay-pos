package com.company.pos.data.settings

import android.content.SharedPreferences
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.Currency
import com.company.pos.domain.DetectorInput
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SmileSensitivity
import com.company.pos.domain.TerminalSettings
import com.company.pos.domain.ThemeMode
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import timber.log.Timber

/** Source of truth for [TerminalSettings]; every change is observable and persisted. */
interface SettingsStore {
    val settings: StateFlow<TerminalSettings>

    fun update(transform: (TerminalSettings) -> TerminalSettings)
}

/** [SettingsStore] backed by [SharedPreferences]; small, synchronous and process-safe enough. */
class SharedPreferencesSettingsStore(
    private val preferences: SharedPreferences,
) : SettingsStore {
    private val state = MutableStateFlow(read())

    override val settings: StateFlow<TerminalSettings> = state.asStateFlow()

    override fun update(transform: (TerminalSettings) -> TerminalSettings) {
        state.update(transform)

        val current = state.value

        preferences
            .edit()
            .putString(KEY_LANGUAGE, current.language.tag)
            .putString(KEY_CURRENCY, current.currency.code)
            .putBoolean(KEY_SOUND, current.soundEnabled)
            .putBoolean(KEY_VOICE, current.voicePrompt)
            .putString(KEY_CAMERA, current.cameraLens.name)
            .putBoolean(KEY_FACE_FRAME, current.showFaceFrame)
            .putBoolean(KEY_SMILE, current.smileRequired)
            .putString(KEY_SMILE_SENSITIVITY, current.smileSensitivity.name)
            .putInt(KEY_SMILE_HOLD, current.smileHoldSeconds)
            .putString(KEY_PAYMENT_FLOW, current.paymentFlow.name)
            .putInt(KEY_DETECTOR_INPUT, current.detectorInputSize)
            .putBoolean(KEY_PRINT_RECEIPT, current.printDemoReceipt)
            .putString(KEY_THEME_MODE, current.themeMode.name)
            .putString(KEY_ACCENT, current.accent.name)
            .putBoolean(KEY_EXCHANGE_HINT, current.showExchangeHint)
            .apply()

        Timber.i(
            "settings saved: language=%s currency=%s sound=%s voice=%s camera=%s faceFrame=%s smile=%s/%s hold=%ss flow=%s detector=%s receipt=%s theme=%s/%s exchangeHint=%s",
            current.language.tag,
            current.currency.code,
            current.soundEnabled,
            current.voicePrompt,
            current.cameraLens,
            current.showFaceFrame,
            current.smileRequired,
            current.smileSensitivity,
            current.smileHoldSeconds,
            current.paymentFlow,
            current.detectorInputSize,
            current.printDemoReceipt,
            current.themeMode,
            current.accent,
            current.showExchangeHint,
        )
    }

    private fun read(): TerminalSettings {
        val defaults = TerminalSettings()

        return TerminalSettings(
            language = AppLanguage.fromTag(preferences.getString(KEY_LANGUAGE, null)),
            currency = Currency.fromCode(preferences.getString(KEY_CURRENCY, null)),
            soundEnabled = preferences.getBoolean(KEY_SOUND, defaults.soundEnabled),
            voicePrompt = preferences.getBoolean(KEY_VOICE, defaults.voicePrompt),
            cameraLens = CameraLens.fromName(preferences.getString(KEY_CAMERA, null)),
            showFaceFrame = preferences.getBoolean(KEY_FACE_FRAME, defaults.showFaceFrame),
            smileRequired = preferences.getBoolean(KEY_SMILE, defaults.smileRequired),
            smileSensitivity = SmileSensitivity.fromName(preferences.getString(KEY_SMILE_SENSITIVITY, null)),
            smileHoldSeconds =
                SmileCheck.holdSecondsOrDefault(preferences.getInt(KEY_SMILE_HOLD, defaults.smileHoldSeconds)),
            paymentFlow = PaymentFlow.fromName(preferences.getString(KEY_PAYMENT_FLOW, null)),
            detectorInputSize =
                DetectorInput.sizeOrDefault(preferences.getInt(KEY_DETECTOR_INPUT, defaults.detectorInputSize)),
            printDemoReceipt = preferences.getBoolean(KEY_PRINT_RECEIPT, defaults.printDemoReceipt),
            themeMode = ThemeMode.fromName(preferences.getString(KEY_THEME_MODE, null)),
            accent = AccentPalette.fromName(preferences.getString(KEY_ACCENT, null)),
            showExchangeHint = preferences.getBoolean(KEY_EXCHANGE_HINT, defaults.showExchangeHint),
        )
    }

    companion object {
        const val FILE_NAME = "terminal_settings"
        private const val KEY_LANGUAGE = "language"
        private const val KEY_CURRENCY = "currency"
        private const val KEY_SOUND = "sound_enabled"
        private const val KEY_VOICE = "voice_prompt"
        private const val KEY_CAMERA = "camera_lens"
        private const val KEY_FACE_FRAME = "show_face_frame"
        private const val KEY_SMILE = "smile_required"
        private const val KEY_SMILE_SENSITIVITY = "smile_sensitivity"
        private const val KEY_SMILE_HOLD = "smile_hold_seconds"
        private const val KEY_PAYMENT_FLOW = "payment_flow"
        private const val KEY_DETECTOR_INPUT = "detector_input_size"
        private const val KEY_PRINT_RECEIPT = "print_demo_receipt"
        private const val KEY_THEME_MODE = "theme_mode"
        private const val KEY_ACCENT = "accent"
        private const val KEY_EXCHANGE_HINT = "show_exchange_hint"
    }
}
