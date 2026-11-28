package com.company.pos.ui.readiness

import com.company.pos.ai.ModelSelfTest
import com.company.pos.data.network.AdmissionCheck
import com.company.pos.data.network.AdmissionProbe
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.ConnectionCheck
import com.company.pos.data.network.ConnectionProbe
import com.company.pos.data.network.StaticClockMonitor
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.TerminalSettings
import com.company.pos.domain.readiness.CameraCheck
import com.company.pos.domain.readiness.CameraProbe
import com.company.pos.domain.readiness.Finding
import com.company.pos.domain.readiness.ReadinessItem
import com.company.pos.domain.readiness.SoundLevels
import com.company.pos.domain.readiness.SoundProbe
import com.company.pos.domain.readiness.Verdict
import com.company.pos.domain.readiness.VoiceCheck
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.MainDispatcherRule
import java.time.Instant
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ShiftReadinessViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val clock = FixedWallClock()
    private val yearAhead: Instant = Instant.ofEpochSecond(FixedWallClock.START_EPOCH_SECOND).plusSeconds(400L * 86_400)

    private class FakeCamera(
        private val answer: CameraCheck = CameraCheck.Opened(150),
        private val hang: Boolean = false,
    ) : CameraProbe {
        val lenses = mutableListOf<CameraLens>()

        override suspend fun check(lens: CameraLens): CameraCheck {
            lenses += lens

            if (hang) {
                awaitCancellation()
            }

            return answer
        }
    }

    private class FakeSound : SoundProbe {
        val spoken = mutableListOf<AppLanguage>()

        override fun levels() = SoundLevels(cuePercent = 80, voicePercent = 60)

        override suspend fun speak(language: AppLanguage): VoiceCheck {
            spoken += language

            return VoiceCheck.Spoken
        }
    }

    private fun model(
        camera: FakeCamera = FakeCamera(),
        sound: FakeSound = FakeSound(),
        settings: TerminalSettings = TerminalSettings(),
        models: suspend () -> ModelSelfTest = { ModelSelfTest(true, 80, true) },
        admission: AdmissionCheck = AdmissionCheck.Admitted,
    ) = ShiftReadinessViewModel(
        probes =
            ReadinessProbes(
                connection =
                    object : ConnectionProbe {
                        override suspend fun check() = ConnectionCheck.Reachable(200, 40, yearAhead)
                    },
                certificate = { yearAhead },
                admission =
                    object : AdmissionProbe {
                        override suspend fun check() = admission
                    },
                clock = StaticClockMonitor().apply { next = ClockStatus.InSync(1) },
                camera = camera,
                models = models,
                sound = sound,
            ),
        settings = { settings },
        wallClock = clock,
    )

    @Test
    fun one_run_checks_all_five_items_and_reports_ready() =
        runTest(main.dispatcher) {
            val sound = FakeSound()
            val camera = FakeCamera()
            val readiness =
                model(
                    camera = camera,
                    sound = sound,
                    settings = TerminalSettings(cameraLens = CameraLens.BACK, language = AppLanguage.RUSSIAN),
                )

            readiness.run()
            assertTrue(readiness.state.value.running)
            advanceUntilIdle()

            val state = readiness.state.value
            val report = requireNotNull(state.report)

            assertFalse(state.running)
            assertEquals(ReadinessItem.entries, report.results.map { it.item })
            assertEquals(Verdict.PASS, report.verdict)
            assertEquals(FixedWallClock.START_EPOCH_SECOND, report.finishedAtEpochSecond)
            assertEquals(listOf(CameraLens.BACK), camera.lenses)
            assertEquals(listOf(AppLanguage.RUSSIAN), sound.spoken)
        }

    @Test
    fun the_voice_is_not_tried_when_the_prompt_is_off() =
        runTest(main.dispatcher) {
            val sound = FakeSound()
            val readiness = model(sound = sound, settings = TerminalSettings(voicePrompt = false))

            readiness.run()
            advanceUntilIdle()

            val result = requireNotNull(readiness.state.value.results[ReadinessItem.SOUND])

            assertTrue(sound.spoken.isEmpty())
            assertTrue(Finding.VoiceOff in result.findings)
        }

    @Test
    fun a_check_that_hangs_times_out_and_fails_the_shift() =
        runTest(main.dispatcher) {
            val readiness = model(camera = FakeCamera(hang = true))

            readiness.run()
            advanceUntilIdle()

            val report = requireNotNull(readiness.state.value.report)

            assertEquals(Verdict.FAIL, report.verdict)
            assertEquals(listOf(Finding.TimedOut), report.results.single { it.item == ReadinessItem.CAMERA }.findings)
            assertEquals(Verdict.PASS, report.results.single { it.item == ReadinessItem.CLOCK }.verdict)
        }

    @Test
    fun a_check_that_throws_fails_its_item_and_the_others_still_report() =
        runTest(main.dispatcher) {
            val readiness = model(models = { throw IllegalStateException("runtime gone") })

            readiness.run()
            advanceUntilIdle()

            val report = requireNotNull(readiness.state.value.report)

            assertEquals(
                listOf(Finding.CheckError),
                report.results.single { it.item == ReadinessItem.FACE_MODEL }.findings,
            )
            assertEquals(5, report.results.size)
        }

    @Test
    fun a_second_tap_while_running_starts_nothing() =
        runTest(main.dispatcher) {
            val camera = FakeCamera()
            val readiness = model(camera = camera)

            readiness.run()
            readiness.run()
            advanceUntilIdle()

            assertEquals(1, camera.lenses.size)
        }

    @Test
    fun running_again_clears_the_previous_report_first() =
        runTest(main.dispatcher) {
            val readiness = model(admission = AdmissionCheck.Blocked)

            readiness.run()
            advanceUntilIdle()
            assertEquals(
                Verdict.FAIL,
                readiness.state.value.report
                    ?.verdict,
            )

            readiness.run()
            assertNull(readiness.state.value.report)
            assertTrue(
                readiness.state.value.results
                    .isEmpty(),
            )
            advanceUntilIdle()
            assertEquals(
                Verdict.FAIL,
                readiness.state.value.report
                    ?.verdict,
            )
        }
}
