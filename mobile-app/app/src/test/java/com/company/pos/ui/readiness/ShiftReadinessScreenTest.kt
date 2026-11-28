package com.company.pos.ui.readiness

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.data.network.ConnectionProblem
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.readiness.CameraFailure
import com.company.pos.domain.readiness.Finding
import com.company.pos.domain.readiness.ItemResult
import com.company.pos.domain.readiness.ReadinessItem
import com.company.pos.domain.readiness.ReadinessReport
import com.company.pos.domain.readiness.Verdict
import com.company.pos.domain.readiness.VoiceFailure
import com.company.pos.testing.RecordingFeedbackPlayer
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import com.company.pos.ui.feedback.Cue
import java.time.ZoneOffset
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class ShiftReadinessScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val feedback = RecordingFeedbackPlayer()
    private var runs = 0
    private var closes = 0

    private fun show(
        state: ReadinessState,
        language: AppLanguage = AppLanguage.SPANISH_UY,
    ) {
        compose.setContent {
            TerminalTestHost(language, feedback) {
                ShiftReadinessScreen(
                    state = state,
                    actions = ReadinessActions(onRun = { runs++ }, onClose = { closes++ }),
                    zone = ZoneOffset.ofHours(-3),
                )
            }
        }
    }

    private val failing =
        listOf(
            ItemResult(
                ReadinessItem.CONNECTION,
                listOf(
                    Finding.GatewayReachable(85, Verdict.PASS),
                    Finding.ClientCertificateValid(12, Verdict.WARN),
                    Finding.TerminalUnknown,
                ),
            ),
            ItemResult(ReadinessItem.CLOCK, listOf(Finding.ClockSkewed(-95))),
            ItemResult(ReadinessItem.CAMERA, listOf(Finding.CameraFailed(CameraLens.BACK, CameraFailure.IN_USE))),
            ItemResult(ReadinessItem.FACE_MODEL, listOf(Finding.DetectorRan(120, Verdict.PASS))),
            ItemResult(
                ReadinessItem.SOUND,
                listOf(
                    Finding.CueVolume(70, Verdict.PASS),
                    Finding.VoiceUnavailable(AppLanguage.SPANISH_UY, VoiceFailure.NO_LANGUAGE),
                ),
            ),
        )

    @Test
    fun before_a_run_every_item_waits_and_the_button_starts_it() {
        show(ReadinessState())

        compose.onNodeWithText("Preparación del turno").assertExists()
        ReadinessItem.entries.forEach { compose.onNodeWithTag("readiness-item-${it.name.lowercase()}").assertExists() }
        compose.onNodeWithTag("readiness-run").performScrollTo().performClick()

        assertEquals(1, runs)
    }

    @Test
    fun while_running_the_button_is_disabled() {
        show(ReadinessState(running = true, results = mapOf(ReadinessItem.CLOCK to failing[1])))

        compose.onNodeWithTag("readiness-run").performScrollTo().assertIsNotEnabled()
        compose.onNodeWithText("Desajustado -95 s: corregí la fecha y la hora").assertExists()
    }

    @Test
    fun a_failed_report_names_every_problem_and_plays_the_failure_cue() {
        show(
            ReadinessState(results = failing.associateBy { it.item }, report = ReadinessReport(failing, 1_800_000_000)),
        )

        compose.onNodeWithText("No está listo").assertExists()
        compose.onNodeWithText("Comprobado a las 05:00:00 -03:00").assertExists()
        compose.onNodeWithText("Servidor alcanzable, 85 ms").assertExists()
        compose.onNodeWithText("Certificado del terminal: vence en 12 días").assertExists()
        compose.onNodeWithText("El servidor no conoce este terminal: hay que registrarlo").assertExists()
        compose.onNodeWithText("La cámara (trasera) no abre: la usa otra aplicación").performScrollTo().assertExists()
        compose.onNodeWithText("Voz (Español): no hay voz para el idioma").performScrollTo().assertExists()
        compose.onNodeWithTag("readiness-close").performScrollTo().performClick()

        assertEquals(listOf(Cue.FAILURE), feedback.played)
        assertEquals(1, closes)
    }

    @Test
    fun a_passing_report_reads_ready_in_russian_and_plays_the_success_cue() {
        val results = listOf(ItemResult(ReadinessItem.CONNECTION, listOf(Finding.TerminalAdmitted)))

        show(
            ReadinessState(
                results =
                    results.associateBy {
                        it.item
                    },
                report = ReadinessReport(results, 0),
            ),
            AppLanguage.RUSSIAN,
        )

        compose.onNodeWithText("Готов к смене").assertExists()
        compose.onNodeWithText("Сервер принимает этот терминал").assertExists()
        compose.onNodeWithText("Проверить снова").performScrollTo().assertExists()

        assertEquals(listOf(Cue.SUCCESS), feedback.played)
    }

    @Test
    fun every_finding_has_words_in_every_language() {
        val findings =
            listOf(
                Finding.GatewayReachable(1, Verdict.WARN),
                Finding.GatewayFailed(ConnectionProblem.HTTP_STATUS, 502),
                Finding.GatewayFailed(ConnectionProblem.UNREACHABLE, null),
                Finding.ClientCertificateMissing,
                Finding.ClientCertificateValid(0, Verdict.FAIL),
                Finding.GatewayCertificateValid(40, Verdict.PASS),
                Finding.GatewayCertificateValid(-1, Verdict.FAIL),
                Finding.GatewayCertificateUnread,
                Finding.TerminalBlocked,
                Finding.TerminalRequestRefused(400),
                Finding.TerminalUnverified(404),
                Finding.ClockInSync(0),
                Finding.ClockUnmeasured,
                Finding.CameraOpened(CameraLens.FRONT, 90),
                Finding.CameraPermissionMissing,
                Finding.CameraNotFound(CameraLens.BACK),
                Finding.DetectorRan(900, Verdict.WARN),
                Finding.DetectorMissing,
                Finding.DetectorFailed,
                Finding.LivenessModelMissing,
                Finding.SoundOff,
                Finding.CueVolume(5, Verdict.WARN),
                Finding.VoiceSpoken(AppLanguage.ENGLISH),
                Finding.VoiceOff,
                Finding.TimedOut,
                Finding.CheckError,
            ) +
                CameraFailure.entries.map { Finding.CameraFailed(CameraLens.FRONT, it) } +
                VoiceFailure.entries.map { Finding.VoiceUnavailable(AppLanguage.RUSSIAN, it) }
        val results = listOf(ItemResult(ReadinessItem.CONNECTION, findings))

        var language by mutableStateOf(AppLanguage.SPANISH_UY)

        compose.setContent {
            TerminalTestHost(language, feedback) {
                ShiftReadinessScreen(
                    state =
                        ReadinessState(
                            results = results.associateBy { it.item },
                            report = ReadinessReport(results, 0),
                        ),
                    actions = ReadinessActions({}, {}),
                )
            }
        }

        AppLanguage.entries.forEach {
            language = it
            compose.waitForIdle()
            compose.onNodeWithTag("readiness-screen").assertExists()
        }
    }
}
