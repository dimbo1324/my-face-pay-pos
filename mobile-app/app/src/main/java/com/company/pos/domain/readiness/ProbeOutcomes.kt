package com.company.pos.domain.readiness

import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens

/** What opening the configured camera once showed. */
sealed interface CameraCheck {
    data class Opened(
        val openMs: Long,
    ) : CameraCheck

    data object PermissionMissing : CameraCheck

    data object NotFound : CameraCheck

    data class Failed(
        val reason: CameraFailure,
    ) : CameraCheck
}

/** Opens a camera and closes it again, nothing more: no frame is taken or kept. */
interface CameraProbe {
    suspend fun check(lens: CameraLens): CameraCheck
}

/** Whether the speech engine said the test phrase to its end. */
sealed interface VoiceCheck {
    data object Spoken : VoiceCheck

    data class Unavailable(
        val reason: VoiceFailure,
    ) : VoiceCheck
}

/** The loudness of the two audio streams the terminal uses, in percent of their maximum. */
data class SoundLevels(
    /** The stream of the cue sounds (`USAGE_ASSISTANCE_SONIFICATION`). */
    val cuePercent: Int,
    /** The stream the speech engine plays on. */
    val voicePercent: Int,
)

/** Reads the volumes and has the speech engine say a short test phrase in [AppLanguage]. */
interface SoundProbe {
    fun levels(): SoundLevels

    suspend fun speak(language: AppLanguage): VoiceCheck
}
