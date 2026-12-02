package com.company.pos.domain

import androidx.compose.runtime.Immutable

/** Which physical camera faces the customer. */
enum class CameraLens {
    FRONT,
    BACK,
    ;

    /** Front-camera analysis frames are not mirrored by CameraX, the preview is. */
    val mirrorsPreview: Boolean
        get() = this == FRONT

    companion object {
        val DEFAULT: CameraLens = FRONT

        fun fromName(name: String?): CameraLens = entries.firstOrNull { it.name == name } ?: DEFAULT
    }
}

/**
 * How broad a smile confirms a payment: the share by which the mouth must widen against the
 * neutral face. Uncalibrated until measured on the terminal (stage S8).
 */
enum class SmileSensitivity(
    val widening: Float,
) {
    /** Needs a broad smile; the default until the thresholds are calibrated. */
    LOW(0.20f),
    MEDIUM(0.14f),

    /** A light smile is enough. */
    HIGH(0.09f),
    ;

    companion object {
        val DEFAULT: SmileSensitivity = LOW

        fun fromName(name: String?): SmileSensitivity = entries.firstOrNull { it.name == name } ?: DEFAULT
    }
}

/**
 * Whether a payment waits for the customer's smile, and how broad it must be (decision D-31).
 * Only a debug build may turn it off; [RELEASE] is what every release build uses.
 */
data class SmileCheck(
    val required: Boolean = true,
    val sensitivity: SmileSensitivity = SmileSensitivity.DEFAULT,
) {
    companion object {
        val RELEASE = SmileCheck()
    }
}

/** Cashier-controlled terminal preferences, persisted across restarts. */
@Immutable
data class TerminalSettings(
    val language: AppLanguage = AppLanguage.DEFAULT,
    val currency: Currency = Currency.DEFAULT,
    val soundEnabled: Boolean = true,
    /** Says "smile to pay" aloud, for a customer who faces the back camera and not the screen. */
    val voicePrompt: Boolean = true,
    val cameraLens: CameraLens = CameraLens.DEFAULT,
    val showFaceFrame: Boolean = false,
    val smileRequired: Boolean = true,
    val smileSensitivity: SmileSensitivity = SmileSensitivity.DEFAULT,
    val themeMode: ThemeMode = ThemeMode.DEFAULT,
    /** The approximate amount in other currencies under the amount (D-48); on by default. */
    val showExchangeHint: Boolean = true,
    val accent: AccentPalette = AccentPalette.DEFAULT,
) {
    /** A nod to home: the amount stands on the Uruguayan flag with the Uruguayan Spanish and the peso. */
    val uruguayanTouch: Boolean
        get() = language == AppLanguage.SPANISH_UY && currency == Currency.UYU

    /** The smile rule this build applies: a release build ignores the debug-only switch. */
    fun smileCheck(debugBuild: Boolean): SmileCheck =
        if (debugBuild) SmileCheck(smileRequired, smileSensitivity) else SmileCheck(sensitivity = smileSensitivity)
}
