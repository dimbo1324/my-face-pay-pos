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

/** Cashier-controlled terminal preferences, persisted across restarts. */
@Immutable
data class TerminalSettings(
    val language: AppLanguage = AppLanguage.DEFAULT,
    val currency: Currency = Currency.DEFAULT,
    val soundEnabled: Boolean = true,
    val cameraLens: CameraLens = CameraLens.DEFAULT,
    val showFaceFrame: Boolean = false,
)
