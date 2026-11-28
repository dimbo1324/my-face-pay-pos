package com.company.pos.data.device

import android.content.Context
import android.content.res.Configuration
import android.media.AudioManager
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.readiness.SoundLevels
import com.company.pos.domain.readiness.SoundProbe
import com.company.pos.domain.readiness.VoiceCheck
import com.company.pos.domain.readiness.VoiceFailure
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import timber.log.Timber

/**
 * The terminal's sound as a customer would hear it: the volume of the cue and speech streams,
 * and a short test phrase said by a speech engine of its own, which is shut down afterwards.
 */
class AndroidSoundProbe(
    context: Context,
    private val initTimeoutMs: Long = INIT_TIMEOUT_MS,
    private val speechTimeoutMs: Long = SPEECH_TIMEOUT_MS,
) : SoundProbe {
    private val context = context.applicationContext

    override fun levels(): SoundLevels {
        val audio = context.getSystemService(AudioManager::class.java) ?: return SoundLevels(0, 0)

        return SoundLevels(
            cuePercent = percent(audio, AudioManager.STREAM_SYSTEM),
            voicePercent = percent(audio, AudioManager.STREAM_MUSIC),
        )
    }

    /** The engine is created on the main thread, where it delivers its callbacks. */
    override suspend fun speak(language: AppLanguage): VoiceCheck {
        val initialised = CompletableDeferred<Int>()
        val engine = withContext(Dispatchers.Main) { TextToSpeech(context) { initialised.complete(it) } }

        return try {
            say(engine, initialised, language)
        } finally {
            engine.stop()
            engine.shutdown()
        }
    }

    private suspend fun say(
        engine: TextToSpeech,
        initialised: CompletableDeferred<Int>,
        language: AppLanguage,
    ): VoiceCheck {
        if (withTimeoutOrNull(initTimeoutMs) { initialised.await() } != TextToSpeech.SUCCESS) {
            Timber.w("sound check: no speech engine")
            return VoiceCheck.Unavailable(VoiceFailure.NO_ENGINE)
        }

        if (engine.setLanguage(language.locale) < TextToSpeech.LANG_AVAILABLE) {
            Timber.w("sound check: no voice for language=%s", language.tag)
            return VoiceCheck.Unavailable(VoiceFailure.NO_LANGUAGE)
        }

        val finished = CompletableDeferred<Boolean>()

        engine.setOnUtteranceProgressListener(
            object : UtteranceProgressListener() {
                override fun onStart(utteranceId: String?) = Unit

                override fun onDone(utteranceId: String?) {
                    finished.complete(true)
                }

                @Deprecated("Deprecated in the platform; the variant with an error code calls it too")
                override fun onError(utteranceId: String?) {
                    finished.complete(false)
                }

                override fun onError(
                    utteranceId: String?,
                    errorCode: Int,
                ) {
                    finished.complete(false)
                }
            },
        )

        if (engine.speak(phrase(language), TextToSpeech.QUEUE_FLUSH, null, UTTERANCE_ID) != TextToSpeech.SUCCESS) {
            return VoiceCheck.Unavailable(VoiceFailure.NOT_SPOKEN)
        }

        val spoken = withTimeoutOrNull(speechTimeoutMs) { finished.await() } == true

        Timber.i("sound check: test phrase spoken=%s language=%s", spoken, language.tag)

        return if (spoken) VoiceCheck.Spoken else VoiceCheck.Unavailable(VoiceFailure.NOT_SPOKEN)
    }

    private fun phrase(language: AppLanguage): String {
        val configuration = Configuration(context.resources.configuration).apply { setLocale(language.locale) }

        return context.createConfigurationContext(configuration).getString(R.string.ready_voice_phrase)
    }

    companion object {
        private const val INIT_TIMEOUT_MS = 4_000L
        private const val SPEECH_TIMEOUT_MS = 6_000L
        private const val UTTERANCE_ID = "readiness-test"
        private const val FULL = 100

        fun percent(
            audio: AudioManager,
            stream: Int,
        ): Int {
            val maximum = audio.getStreamMaxVolume(stream)

            return if (maximum <= 0) 0 else audio.getStreamVolume(stream) * FULL / maximum
        }
    }
}
