package com.company.pos.domain.readiness

import com.company.pos.ai.ModelSelfTest
import com.company.pos.data.network.AdmissionCheck
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.ConnectionCheck
import com.company.pos.data.network.ConnectionProblem
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import java.time.Duration
import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ReadinessRulesTest {
    private val rules = ReadinessRules()
    private val now = Instant.parse("2026-11-28T12:00:00Z")

    private fun inDays(days: Long) = now.plus(Duration.ofDays(days)).plusSeconds(60)

    private fun reachable(
        latencyMs: Long = 120,
        serverDays: Long? = 300,
    ) = ConnectionCheck.Reachable(200, latencyMs, serverDays?.let(::inDays))

    @Test
    fun a_healthy_connection_passes_with_both_certificates_and_the_admission() {
        val result = rules.connection(reachable(), inDays(365), AdmissionCheck.Admitted, now)

        assertEquals(Verdict.PASS, result.verdict)
        assertEquals(
            listOf(
                Finding.GatewayReachable(120, Verdict.PASS),
                Finding.ClientCertificateValid(365, Verdict.PASS),
                Finding.GatewayCertificateValid(300, Verdict.PASS),
                Finding.TerminalAdmitted,
            ),
            result.findings,
        )
    }

    @Test
    fun a_certificate_close_to_its_end_warns_and_an_expired_one_fails() {
        val soon = rules.connection(reachable(), inDays(12), AdmissionCheck.Admitted, now)
        val expired = rules.connection(reachable(), now.minusSeconds(1), AdmissionCheck.Admitted, now)
        val gatewaySoon = rules.connection(reachable(serverDays = 29), inDays(365), AdmissionCheck.Admitted, now)

        assertEquals(Verdict.WARN, soon.verdict)
        assertTrue(Finding.ClientCertificateValid(12, Verdict.WARN) in soon.findings)
        assertEquals(Verdict.FAIL, expired.verdict)
        assertEquals(Verdict.WARN, gatewaySoon.verdict)
    }

    @Test
    fun no_terminal_identity_fails() {
        val result = rules.connection(reachable(), null, AdmissionCheck.Admitted, now)

        assertEquals(Verdict.FAIL, result.verdict)
        assertTrue(Finding.ClientCertificateMissing in result.findings)
    }

    @Test
    fun an_unknown_or_blocked_terminal_fails_and_an_unconfirmed_one_warns() {
        assertEquals(
            Verdict.FAIL,
            rules.connection(reachable(), inDays(365), AdmissionCheck.UnknownTerminal, now).verdict,
        )
        assertEquals(Verdict.FAIL, rules.connection(reachable(), inDays(365), AdmissionCheck.Blocked, now).verdict)
        assertEquals(Verdict.FAIL, rules.connection(reachable(), inDays(365), AdmissionCheck.Refused(400), now).verdict)

        val unverified = rules.connection(reachable(), inDays(365), AdmissionCheck.Unverified(503), now)

        assertEquals(Verdict.WARN, unverified.verdict)
        assertTrue(Finding.TerminalUnverified(503) in unverified.findings)
    }

    @Test
    fun an_unreachable_gateway_fails_without_claims_about_its_certificate() {
        val result =
            rules.connection(
                ConnectionCheck.Failed(ConnectionProblem.TLS_HANDSHAKE),
                inDays(365),
                AdmissionCheck.Unreachable,
                now,
            )

        assertEquals(Verdict.FAIL, result.verdict)
        assertEquals(
            listOf(
                Finding.GatewayFailed(ConnectionProblem.TLS_HANDSHAKE, null),
                Finding.ClientCertificateValid(365, Verdict.PASS),
            ),
            result.findings,
        )
    }

    @Test
    fun a_slow_gateway_and_an_unread_server_certificate_warn() {
        val result =
            rules.connection(
                reachable(latencyMs = 2_000, serverDays = null),
                inDays(365),
                AdmissionCheck.Admitted,
                now,
            )

        assertEquals(Verdict.WARN, result.verdict)
        assertTrue(Finding.GatewayReachable(2_000, Verdict.WARN) in result.findings)
        assertTrue(Finding.GatewayCertificateUnread in result.findings)
    }

    @Test
    fun the_clock_passes_in_sync_and_fails_skewed_or_unmeasured() {
        assertEquals(Verdict.PASS, rules.clock(ClockStatus.InSync(2)).verdict)
        assertEquals(Verdict.FAIL, rules.clock(ClockStatus.Skewed(-95)).verdict)
        assertEquals(Verdict.FAIL, rules.clock(ClockStatus.Unknown).verdict)
    }

    @Test
    fun the_camera_passes_only_when_it_opened() {
        assertEquals(
            listOf(Finding.CameraOpened(CameraLens.BACK, 180)),
            rules.camera(CameraLens.BACK, CameraCheck.Opened(180)).findings,
        )
        assertEquals(Verdict.FAIL, rules.camera(CameraLens.FRONT, CameraCheck.PermissionMissing).verdict)
        assertEquals(Verdict.FAIL, rules.camera(CameraLens.FRONT, CameraCheck.NotFound).verdict)
        assertEquals(
            Finding.CameraFailed(CameraLens.FRONT, CameraFailure.IN_USE),
            rules.camera(CameraLens.FRONT, CameraCheck.Failed(CameraFailure.IN_USE)).findings.single(),
        )
    }

    @Test
    fun the_model_needs_both_models_and_a_run() {
        assertEquals(Verdict.PASS, rules.model(ModelSelfTest(true, 90, true)).verdict)
        assertEquals(Verdict.WARN, rules.model(ModelSelfTest(true, 900, true)).verdict)
        assertEquals(listOf(Finding.DetectorMissing), rules.model(ModelSelfTest(false, null, true)).findings)
        assertEquals(listOf(Finding.DetectorFailed), rules.model(ModelSelfTest(true, null, true)).findings)
        assertEquals(Verdict.WARN, rules.model(ModelSelfTest(true, 90, false)).verdict)
    }

    private fun sound(
        soundEnabled: Boolean = true,
        cue: Int = 70,
        voicePercent: Int = 70,
        voice: VoiceCheck? = VoiceCheck.Spoken,
    ) = SoundObservation(soundEnabled, AppLanguage.SPANISH_UY, SoundLevels(cue, voicePercent), voice)

    @Test
    fun sound_never_fails_a_shift_but_says_what_will_not_be_heard() {
        assertEquals(Verdict.PASS, rules.sound(sound()).verdict)
        assertEquals(Verdict.PASS, rules.sound(sound(voice = null)).findings.maxOf { it.verdict })
        assertEquals(Verdict.WARN, rules.sound(sound(soundEnabled = false)).verdict)
        assertEquals(Verdict.WARN, rules.sound(sound(cue = 5)).verdict)
        assertEquals(
            Finding.VoiceUnavailable(AppLanguage.SPANISH_UY, VoiceFailure.MUTED),
            rules.sound(sound(voicePercent = 0)).findings.last(),
        )
        assertEquals(
            Finding.VoiceUnavailable(AppLanguage.SPANISH_UY, VoiceFailure.NO_LANGUAGE),
            rules.sound(sound(voice = VoiceCheck.Unavailable(VoiceFailure.NO_LANGUAGE))).findings.last(),
        )
    }

    @Test
    fun the_report_is_as_bad_as_its_worst_item() {
        val pass = rules.clock(ClockStatus.InSync(0))
        val warn = rules.sound(sound(soundEnabled = false))
        val fail = rules.timedOut(ReadinessItem.CAMERA)

        assertEquals(Verdict.PASS, ReadinessReport(listOf(pass), 0).verdict)
        assertEquals(Verdict.WARN, ReadinessReport(listOf(pass, warn), 0).verdict)
        assertEquals(Verdict.FAIL, ReadinessReport(listOf(pass, warn, fail), 0).verdict)
        assertEquals(Verdict.FAIL, ReadinessReport(emptyList(), 0).verdict)
        assertEquals(Verdict.FAIL, rules.broken(ReadinessItem.SOUND).verdict)
    }
}
