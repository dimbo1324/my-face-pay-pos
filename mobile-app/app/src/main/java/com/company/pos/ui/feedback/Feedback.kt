package com.company.pos.ui.feedback

import android.content.Context
import android.media.AudioAttributes
import android.media.SoundPool
import android.os.Build
import android.view.HapticFeedbackConstants
import android.view.View
import androidx.annotation.RawRes
import com.company.pos.R
import timber.log.Timber

/** The terminal's audible cues; each maps to a short sound in `res/raw`. */
enum class Cue(
    @param:RawRes val resource: Int,
) {
    TAP(R.raw.pos_tap),
    SCAN_START(R.raw.pos_scan_start),
    FACE_LOCKED(R.raw.pos_face_locked),
    SUCCESS(R.raw.pos_success),
    FAILURE(R.raw.pos_failure),
    ;

    /** The haptic constant for this cue on [sdkInt], or null when the cue is sound-only. */
    fun haptic(sdkInt: Int): Int? =
        when (this) {
            TAP -> {
                HapticFeedbackConstants.KEYBOARD_TAP
            }

            SCAN_START -> {
                null
            }

            FACE_LOCKED -> {
                HapticFeedbackConstants.CLOCK_TICK
            }

            SUCCESS -> {
                if (sdkInt >=
                    Build.VERSION_CODES.R
                ) {
                    HapticFeedbackConstants.CONFIRM
                } else {
                    HapticFeedbackConstants.LONG_PRESS
                }
            }

            FAILURE -> {
                if (sdkInt >=
                    Build.VERSION_CODES.R
                ) {
                    HapticFeedbackConstants.REJECT
                } else {
                    HapticFeedbackConstants.LONG_PRESS
                }
            }
        }
}

/** Plays cues. Implementations must be cheap to call from the UI thread. */
interface FeedbackPlayer {
    fun play(cue: Cue)

    fun release()
}

/** A player that does nothing: previews, tests and muted terminals. */
object SilentFeedbackPlayer : FeedbackPlayer {
    override fun play(cue: Cue) = Unit

    override fun release() = Unit
}

/**
 * Plays cues through [SoundPool] (preloaded, low latency) and, when the device has a
 * vibration motor, a matching haptic on [hostView].
 */
class SoundPoolFeedbackPlayer(
    context: Context,
    private val hostView: View?,
) : FeedbackPlayer {
    private val pool: SoundPool =
        SoundPool
            .Builder()
            .setMaxStreams(MAX_STREAMS)
            .setAudioAttributes(
                AudioAttributes
                    .Builder()
                    .setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build(),
            ).build()

    private val soundIds: Map<Cue, Int> = Cue.entries.associateWith { cue -> pool.load(context, cue.resource, 1) }

    override fun play(cue: Cue) {
        val soundId = soundIds[cue] ?: return
        val stream = pool.play(soundId, VOLUME, VOLUME, 1, 0, 1f)

        if (stream == 0) {
            Timber.w("sound %s not played (not loaded yet)", cue)
        }

        cue.haptic(Build.VERSION.SDK_INT)?.let { hostView?.performHapticFeedback(it) }
    }

    override fun release() {
        pool.release()
    }

    private companion object {
        const val MAX_STREAMS = 3
        const val VOLUME = 0.9f
    }
}
