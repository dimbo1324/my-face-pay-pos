package com.company.pos.ui.readiness

import androidx.annotation.StringRes
import com.company.pos.R
import com.company.pos.data.network.ConnectionProblem
import com.company.pos.domain.CameraLens
import com.company.pos.domain.readiness.CameraFailure
import com.company.pos.domain.readiness.Finding
import com.company.pos.domain.readiness.ReadinessItem
import com.company.pos.domain.readiness.Verdict
import com.company.pos.domain.readiness.VoiceFailure
import com.company.pos.ui.diagnostics.DiagnosticsTexts

/** A string resource with its arguments; an argument may itself be a [ReadinessText]. */
data class ReadinessText(
    @param:StringRes val res: Int,
    val args: List<Any> = emptyList(),
)

/** The words of the readiness screen, testable without Compose. */
object ReadinessTexts {
    fun item(item: ReadinessItem): Int =
        when (item) {
            ReadinessItem.CONNECTION -> R.string.ready_item_connection
            ReadinessItem.CLOCK -> R.string.ready_item_clock
            ReadinessItem.CAMERA -> R.string.ready_item_camera
            ReadinessItem.FACE_MODEL -> R.string.ready_item_model
            ReadinessItem.SOUND -> R.string.ready_item_sound
        }

    fun verdict(verdict: Verdict): Int =
        when (verdict) {
            Verdict.PASS -> R.string.ready_verdict_pass
            Verdict.WARN -> R.string.ready_verdict_warn
            Verdict.FAIL -> R.string.ready_verdict_fail
        }

    fun finding(finding: Finding): ReadinessText =
        when (finding) {
            is Finding.GatewayReachable -> {
                latency(finding)
            }

            is Finding.GatewayFailed -> {
                gatewayFailure(finding)
            }

            Finding.ClientCertificateMissing -> {
                ReadinessText(R.string.ready_client_cert_missing)
            }

            is Finding.ClientCertificateValid -> {
                certificate(finding.daysLeft, client = true)
            }

            is Finding.GatewayCertificateValid -> {
                certificate(finding.daysLeft, client = false)
            }

            Finding.GatewayCertificateUnread -> {
                ReadinessText(R.string.ready_gateway_cert_unread)
            }

            Finding.TerminalAdmitted -> {
                ReadinessText(R.string.ready_terminal_admitted)
            }

            Finding.TerminalUnknown -> {
                ReadinessText(R.string.ready_terminal_unknown)
            }

            Finding.TerminalBlocked -> {
                ReadinessText(R.string.ready_terminal_blocked)
            }

            is Finding.TerminalRequestRefused -> {
                ReadinessText(
                    R.string.ready_terminal_refused,
                    listOf(finding.httpStatus),
                )
            }

            is Finding.TerminalUnverified -> {
                ReadinessText(
                    R.string.ready_terminal_unverified,
                    listOf(finding.httpStatus),
                )
            }

            is Finding.ClockInSync -> {
                ReadinessText(R.string.ready_clock_ok, listOf(finding.skewSeconds))
            }

            is Finding.ClockSkewed -> {
                ReadinessText(R.string.ready_clock_skewed, listOf(finding.skewSeconds))
            }

            Finding.ClockUnmeasured -> {
                ReadinessText(R.string.ready_clock_unmeasured)
            }

            is Finding.CameraOpened -> {
                ReadinessText(
                    R.string.ready_camera_ok,
                    listOf(lens(finding.lens), finding.openMs),
                )
            }

            Finding.CameraPermissionMissing -> {
                ReadinessText(R.string.ready_camera_permission)
            }

            is Finding.CameraNotFound -> {
                ReadinessText(R.string.ready_camera_missing, listOf(lens(finding.lens)))
            }

            is Finding.CameraFailed -> {
                ReadinessText(
                    R.string.ready_camera_failed,
                    listOf(lens(finding.lens), camera(finding.reason)),
                )
            }

            is Finding.DetectorRan -> {
                detector(finding)
            }

            Finding.DetectorMissing -> {
                ReadinessText(R.string.ready_detector_missing)
            }

            Finding.DetectorFailed -> {
                ReadinessText(R.string.ready_detector_failed)
            }

            Finding.LivenessModelMissing -> {
                ReadinessText(R.string.ready_liveness_missing)
            }

            Finding.SoundOff -> {
                ReadinessText(R.string.ready_sound_off)
            }

            is Finding.CueVolume -> {
                cue(finding)
            }

            is Finding.VoiceSpoken -> {
                ReadinessText(R.string.ready_voice_spoken, listOf(finding.language.nativeName))
            }

            is Finding.VoiceUnavailable -> {
                ReadinessText(
                    R.string.ready_voice_unavailable,
                    listOf(finding.language.nativeName, voice(finding.reason)),
                )
            }

            Finding.VoiceOff -> {
                ReadinessText(R.string.ready_voice_off)
            }

            Finding.TimedOut -> {
                ReadinessText(R.string.ready_timed_out)
            }

            Finding.CheckError -> {
                ReadinessText(R.string.ready_check_error)
            }
        }

    private fun latency(finding: Finding.GatewayReachable) =
        ReadinessText(
            if (finding.verdict == Verdict.PASS) R.string.ready_gateway_ok else R.string.ready_gateway_slow,
            listOf(finding.latencyMs),
        )

    private fun gatewayFailure(finding: Finding.GatewayFailed) =
        if (finding.problem == ConnectionProblem.HTTP_STATUS) {
            ReadinessText(R.string.diag_conn_http, listOf(finding.httpStatus ?: 0))
        } else {
            ReadinessText(DiagnosticsTexts.problem(finding.problem))
        }

    private fun certificate(
        daysLeft: Long,
        client: Boolean,
    ) = when {
        daysLeft <= 0 && client -> ReadinessText(R.string.ready_client_cert_expired)
        daysLeft <= 0 -> ReadinessText(R.string.ready_gateway_cert_expired)
        client -> ReadinessText(R.string.ready_client_cert_days, listOf(daysLeft))
        else -> ReadinessText(R.string.ready_gateway_cert_days, listOf(daysLeft))
    }

    private fun detector(finding: Finding.DetectorRan) =
        ReadinessText(
            if (finding.verdict == Verdict.PASS) R.string.ready_detector_ok else R.string.ready_detector_slow,
            listOf(finding.inferenceMs),
        )

    private fun cue(finding: Finding.CueVolume) =
        ReadinessText(
            if (finding.verdict == Verdict.PASS) R.string.ready_cue_volume else R.string.ready_cue_quiet,
            listOf(finding.percent),
        )

    private fun lens(lens: CameraLens) =
        ReadinessText(
            when (lens) {
                CameraLens.FRONT -> R.string.ready_lens_front
                CameraLens.BACK -> R.string.ready_lens_back
            },
        )

    private fun camera(reason: CameraFailure) =
        ReadinessText(
            when (reason) {
                CameraFailure.IN_USE -> R.string.ready_camera_in_use
                CameraFailure.DISABLED -> R.string.ready_camera_disabled
                CameraFailure.DEVICE_ERROR -> R.string.ready_camera_device_error
                CameraFailure.DISCONNECTED -> R.string.ready_camera_disconnected
                CameraFailure.OTHER -> R.string.ready_camera_other
            },
        )

    private fun voice(reason: VoiceFailure) =
        ReadinessText(
            when (reason) {
                VoiceFailure.NO_ENGINE -> R.string.ready_voice_no_engine
                VoiceFailure.NO_LANGUAGE -> R.string.ready_voice_no_language
                VoiceFailure.NOT_SPOKEN -> R.string.ready_voice_not_spoken
                VoiceFailure.MUTED -> R.string.ready_voice_muted
            },
        )
}
