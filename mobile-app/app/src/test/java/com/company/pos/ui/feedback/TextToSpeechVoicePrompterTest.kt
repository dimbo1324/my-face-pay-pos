package com.company.pos.ui.feedback

import android.content.Context
import android.speech.tts.TextToSpeech
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.AppLanguage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Shadows.shadowOf
import org.robolectric.shadows.ShadowTextToSpeech

@RunWith(AndroidJUnit4::class)
class TextToSpeechVoicePrompterTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()

    private fun prompter(status: Int? = TextToSpeech.SUCCESS): Pair<TextToSpeechVoicePrompter, ShadowTextToSpeech> {
        val prompter = TextToSpeechVoicePrompter(context)
        val engine = shadowOf(ShadowTextToSpeech.getLastTextToSpeechInstance())

        status?.let { engine.onInitListener.onInit(it) }

        return prompter to engine
    }

    @Test
    fun `the prompt is said in the chosen language with the on-screen text`() {
        AppLanguage.entries.forEach { ShadowTextToSpeech.addLanguageAvailability(it.locale) }

        val (prompter, engine) = prompter()

        assertTrue(prompter.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.SPANISH_UY))
        assertTrue(prompter.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.SPANISH_UY))
        assertTrue(prompter.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.ENGLISH))
        assertTrue(prompter.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.RUSSIAN))

        assertEquals(
            listOf(
                "Primero mirá tranquilo a la cámara, después sonreí para pagar",
                "Primero mirá tranquilo a la cámara, después sonreí para pagar",
                "First look calmly at the camera, then smile to pay",
                "Сначала спокойно посмотрите в камеру, потом улыбнитесь, чтобы оплатить",
            ),
            engine.spokenTextList,
        )
        assertEquals(AppLanguage.RUSSIAN.locale, engine.currentLanguage)
        assertEquals(TextToSpeech.QUEUE_FLUSH, engine.queueMode)

        prompter.stop()

        assertTrue(engine.isStopped)
    }

    @Test
    fun `a language without a voice is not spoken`() {
        ShadowTextToSpeech.addLanguageAvailability(AppLanguage.ENGLISH.locale)

        val (prompter, engine) = prompter()

        assertFalse(prompter.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.RUSSIAN))
        assertNull(engine.lastSpokenText)
        assertTrue(prompter.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.ENGLISH))
    }

    @Test
    fun `an engine that is not ready or failed to start says nothing`() {
        AppLanguage.entries.forEach { ShadowTextToSpeech.addLanguageAvailability(it.locale) }

        val (pending, pendingEngine) = prompter(status = null)

        assertFalse(pending.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.ENGLISH))
        pending.stop()
        assertNull(pendingEngine.lastSpokenText)

        val (failed, failedEngine) = prompter(status = TextToSpeech.ERROR)

        assertFalse(failed.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.ENGLISH))
        assertNull(failedEngine.lastSpokenText)
    }

    @Test
    fun `a released prompter shuts the engine down once and says nothing`() {
        AppLanguage.entries.forEach { ShadowTextToSpeech.addLanguageAvailability(it.locale) }

        val (prompter, engine) = prompter()

        prompter.release()
        prompter.release()
        prompter.stop()

        assertTrue(engine.isShutdown)
        assertFalse(prompter.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.ENGLISH))
        assertNull(engine.lastSpokenText)
    }

    @Test
    fun `the silent prompter never speaks`() {
        assertFalse(SilentVoicePrompter.speak(VoicePrompt.SMILE_TO_PAY, AppLanguage.ENGLISH))
        SilentVoicePrompter.stop()
        SilentVoicePrompter.release()
    }
}
