package com.company.pos.ui.feedback

import android.content.Context
import android.content.res.Configuration
import android.speech.tts.TextToSpeech
import androidx.annotation.StringRes
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import timber.log.Timber

/** The phrases the terminal can say aloud; the text is the on-screen wording of the same moment. */
enum class VoicePrompt(
    @param:StringRes val text: Int,
) {
    SMILE_TO_PAY(R.string.voice_smile_prompt),
}

/**
 * Says short prompts to a customer who may not see the screen (the back camera faces them).
 * Called from the main thread; no call blocks until the speech ends.
 */
interface VoicePrompter {
    /**
     * Starts saying [prompt] in [language], replacing whatever is being said. False when nothing
     * will be heard (no speech engine, or no voice for [language]); the cue sound then stands alone.
     */
    fun speak(
        prompt: VoicePrompt,
        language: AppLanguage,
    ): Boolean

    /** Cuts the current prompt short; harmless when nothing is being said. */
    fun stop()

    /** Frees the speech engine; the prompter says nothing afterwards. */
    fun release()
}

/** A prompter that never speaks: previews, tests and terminals without a speech engine. */
object SilentVoicePrompter : VoicePrompter {
    override fun speak(
        prompt: VoicePrompt,
        language: AppLanguage,
    ): Boolean = false

    override fun stop() = Unit

    override fun release() = Unit
}

/**
 * Speaks through the platform [TextToSpeech] engine, which is bound once, when this prompter is
 * built: binding takes a moment, so a prompt asked for before the engine is ready is skipped,
 * not delayed. The language of the engine follows the language of each prompt.
 */
class TextToSpeechVoicePrompter(
    context: Context,
) : VoicePrompter {
    private val context: Context = context.applicationContext

    @Volatile
    private var ready = false

    @Volatile
    private var released = false

    private var selected: AppLanguage? = null

    private val engine: TextToSpeech = TextToSpeech(this.context, ::onEngineInit)

    override fun speak(
        prompt: VoicePrompt,
        language: AppLanguage,
    ): Boolean {
        if (!ready || released) {
            Timber.w("voice prompt skipped, the speech engine is not ready: prompt=%s released=%s", prompt, released)

            return false
        }

        if (!select(language)) {
            return false
        }

        val result = engine.speak(text(prompt, language), TextToSpeech.QUEUE_FLUSH, null, prompt.name)

        if (result != TextToSpeech.SUCCESS) {
            Timber.w("voice prompt refused by the speech engine: prompt=%s result=%d", prompt, result)

            return false
        }

        Timber.i("voice prompt started: prompt=%s language=%s", prompt, language.tag)

        return true
    }

    override fun stop() {
        if (ready && !released) {
            engine.stop()
        }
    }

    override fun release() {
        if (released) {
            return
        }

        released = true
        engine.stop()
        engine.shutdown()
        Timber.i("speech engine released")
    }

    private fun onEngineInit(status: Int) {
        ready = status == TextToSpeech.SUCCESS

        if (ready) {
            Timber.i("speech engine ready")
        } else {
            Timber.w("speech engine unavailable, prompts fall back to the cue sound: status=%d", status)
        }
    }

    private fun select(language: AppLanguage): Boolean {
        if (language == selected) {
            return true
        }

        val result = engine.setLanguage(language.locale)

        if (result < TextToSpeech.LANG_AVAILABLE) {
            Timber.w(
                "no voice for the language, prompts fall back to the cue sound: language=%s result=%d",
                language.tag,
                result,
            )

            return false
        }

        selected = language

        return true
    }

    private fun text(
        prompt: VoicePrompt,
        language: AppLanguage,
    ): String {
        val configuration = Configuration(context.resources.configuration).apply { setLocale(language.locale) }

        return context.createConfigurationContext(configuration).getString(prompt.text)
    }
}
