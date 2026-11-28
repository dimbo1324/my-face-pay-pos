package com.company.pos.data.device

import android.app.Application
import android.media.AudioManager
import android.speech.tts.TextToSpeech
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.readiness.SoundLevels
import com.company.pos.domain.readiness.VoiceCheck
import com.company.pos.domain.readiness.VoiceFailure
import com.company.pos.testing.MainDispatcherRule
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Shadows.shadowOf
import org.robolectric.shadows.ShadowTextToSpeech

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class AndroidSoundProbeTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val audio = app.getSystemService(AudioManager::class.java)

    private fun probe() = AndroidSoundProbe(app, initTimeoutMs = 1_000, speechTimeoutMs = 1_000)

    private fun engine() = shadowOf(ShadowTextToSpeech.getLastTextToSpeechInstance())

    @Test
    fun the_levels_are_percent_of_each_stream_maximum() {
        audio.setStreamVolume(AudioManager.STREAM_SYSTEM, audio.getStreamMaxVolume(AudioManager.STREAM_SYSTEM), 0)
        audio.setStreamVolume(AudioManager.STREAM_MUSIC, 0, 0)

        assertEquals(SoundLevels(cuePercent = 100, voicePercent = 0), probe().levels())
    }

    @Test
    fun an_engine_that_never_starts_is_no_engine() =
        runTest(main.dispatcher) {
            assertEquals(VoiceCheck.Unavailable(VoiceFailure.NO_ENGINE), probe().speak(AppLanguage.SPANISH_UY))
        }

    @Test
    fun a_language_without_a_voice_is_reported() =
        runTest(main.dispatcher) {
            val result = async { probe().speak(AppLanguage.RUSSIAN) }

            runCurrent()
            engine().onInitListener.onInit(TextToSpeech.SUCCESS)

            assertEquals(VoiceCheck.Unavailable(VoiceFailure.NO_LANGUAGE), result.await())
        }

    @Test
    fun the_phrase_spoken_to_its_end_passes_and_the_engine_is_shut_down() =
        runTest(main.dispatcher) {
            ShadowTextToSpeech.addLanguageAvailability(AppLanguage.ENGLISH.locale)

            val result = async { probe().speak(AppLanguage.ENGLISH) }

            runCurrent()
            engine().onInitListener.onInit(TextToSpeech.SUCCESS)
            runCurrent()

            val shadow = engine()

            assertEquals("Sound check. The terminal is ready.", shadow.lastSpokenText)
            shadow.utteranceProgressListener.onDone("readiness-test")

            assertEquals(VoiceCheck.Spoken, result.await())
            assertEquals(true, shadow.isShutdown)
        }

    @Test
    fun a_phrase_that_never_ends_is_not_spoken() =
        runTest(main.dispatcher) {
            ShadowTextToSpeech.addLanguageAvailability(AppLanguage.ENGLISH.locale)

            val result = async { probe().speak(AppLanguage.ENGLISH) }

            runCurrent()
            engine().onInitListener.onInit(TextToSpeech.SUCCESS)

            assertEquals(VoiceCheck.Unavailable(VoiceFailure.NOT_SPOKEN), result.await())
        }
}
