package com.company.pos.domain.readiness

import com.company.pos.ai.ModelSelfTest
import com.company.pos.data.network.AdmissionCheck
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.ConnectionCheck
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import java.time.Duration
import java.time.Instant

/** What the sound check saw: the cashier's settings, the volumes and the test phrase. */
data class SoundObservation(
    val soundEnabled: Boolean,
    val language: AppLanguage,
    val levels: SoundLevels,
    /** Null when the voice prompt is off and the phrase was not tried. */
    val voice: VoiceCheck?,
)

/**
 * Turns what the probes saw into findings. A missing piece the payment needs (connection,
 * certificate, registration, clock, camera, models) fails; what only degrades the experience
 * (a slow answer, a certificate close to its end, no voice) warns. Thresholds are starting
 * values for the NEW9220 and are constructor parameters, not literals in the checks.
 */
class ReadinessRules(
    private val certificateWarnDays: Long = CERTIFICATE_WARN_DAYS,
    private val slowGatewayMs: Long = SLOW_GATEWAY_MS,
    private val slowDetectorMs: Long = SLOW_DETECTOR_MS,
    private val quietPercent: Int = QUIET_PERCENT,
) {
    fun connection(
        check: ConnectionCheck,
        clientCertificateNotAfter: Instant?,
        admission: AdmissionCheck,
        now: Instant,
    ): ItemResult {
        val findings = mutableListOf<Finding>()

        when (check) {
            is ConnectionCheck.Reachable -> {
                val slow = check.latencyMs > slowGatewayMs

                findings += Finding.GatewayReachable(check.latencyMs, if (slow) Verdict.WARN else Verdict.PASS)
            }

            is ConnectionCheck.Failed -> {
                findings += Finding.GatewayFailed(check.problem, check.httpStatus)
            }
        }

        findings +=
            clientCertificateNotAfter?.let { Finding.ClientCertificateValid(daysLeft(now, it), expiry(now, it)) }
                ?: Finding.ClientCertificateMissing

        if (check is ConnectionCheck.Reachable) {
            findings +=
                check.serverCertificateNotAfter?.let {
                    Finding.GatewayCertificateValid(daysLeft(now, it), expiry(now, it))
                } ?: Finding.GatewayCertificateUnread
        }

        admission(admission)?.let { findings += it }

        return ItemResult(ReadinessItem.CONNECTION, findings)
    }

    fun clock(status: ClockStatus): ItemResult =
        ItemResult(
            ReadinessItem.CLOCK,
            listOf(
                when (status) {
                    is ClockStatus.InSync -> Finding.ClockInSync(status.skewSeconds)
                    is ClockStatus.Skewed -> Finding.ClockSkewed(status.skewSeconds)
                    ClockStatus.Unknown -> Finding.ClockUnmeasured
                },
            ),
        )

    fun camera(
        lens: CameraLens,
        check: CameraCheck,
    ): ItemResult =
        ItemResult(
            ReadinessItem.CAMERA,
            listOf(
                when (check) {
                    is CameraCheck.Opened -> Finding.CameraOpened(lens, check.openMs)
                    CameraCheck.PermissionMissing -> Finding.CameraPermissionMissing
                    CameraCheck.NotFound -> Finding.CameraNotFound(lens)
                    is CameraCheck.Failed -> Finding.CameraFailed(lens, check.reason)
                },
            ),
        )

    fun model(test: ModelSelfTest): ItemResult {
        val detector =
            when {
                !test.detectorLoaded -> {
                    Finding.DetectorMissing
                }

                test.detectorRanMs == null -> {
                    Finding.DetectorFailed
                }

                else -> {
                    Finding.DetectorRan(
                        test.detectorRanMs,
                        if (test.detectorRanMs >
                            slowDetectorMs
                        ) {
                            Verdict.WARN
                        } else {
                            Verdict.PASS
                        },
                    )
                }
            }
        val findings = mutableListOf(detector)

        if (!test.livenessLoaded) {
            findings += Finding.LivenessModelMissing
        }

        return ItemResult(ReadinessItem.FACE_MODEL, findings)
    }

    fun sound(observation: SoundObservation): ItemResult {
        val findings = mutableListOf<Finding>()

        if (observation.soundEnabled) {
            val quiet = observation.levels.cuePercent < quietPercent

            findings += Finding.CueVolume(observation.levels.cuePercent, if (quiet) Verdict.WARN else Verdict.PASS)
        } else {
            findings += Finding.SoundOff
        }

        findings +=
            when (val voice = observation.voice) {
                null -> {
                    Finding.VoiceOff
                }

                VoiceCheck.Spoken -> {
                    if (observation.levels.voicePercent < quietPercent) {
                        Finding.VoiceUnavailable(observation.language, VoiceFailure.MUTED)
                    } else {
                        Finding.VoiceSpoken(observation.language)
                    }
                }

                is VoiceCheck.Unavailable -> {
                    Finding.VoiceUnavailable(observation.language, voice.reason)
                }
            }

        return ItemResult(ReadinessItem.SOUND, findings)
    }

    /** A check that gave no answer in time: it failed, whatever it is. */
    fun timedOut(item: ReadinessItem): ItemResult = ItemResult(item, listOf(Finding.TimedOut))

    /** A check that threw: it failed, and the log has the reason. */
    fun broken(item: ReadinessItem): ItemResult = ItemResult(item, listOf(Finding.CheckError))

    private fun admission(check: AdmissionCheck): Finding? =
        when (check) {
            AdmissionCheck.Admitted -> Finding.TerminalAdmitted

            AdmissionCheck.UnknownTerminal -> Finding.TerminalUnknown

            AdmissionCheck.Blocked -> Finding.TerminalBlocked

            is AdmissionCheck.Refused -> Finding.TerminalRequestRefused(check.httpStatus)

            is AdmissionCheck.Unverified -> Finding.TerminalUnverified(check.httpStatus)

            // The connection finding already says why nothing answered.
            AdmissionCheck.Unreachable -> null
        }

    private fun expiry(
        now: Instant,
        notAfter: Instant,
    ): Verdict =
        when {
            !notAfter.isAfter(now) -> Verdict.FAIL
            daysLeft(now, notAfter) < certificateWarnDays -> Verdict.WARN
            else -> Verdict.PASS
        }

    private fun daysLeft(
        now: Instant,
        notAfter: Instant,
    ): Long = Duration.between(now, notAfter).toDays()

    companion object {
        /** The monitoring alert of idea 6 warns 30 days ahead too. */
        const val CERTIFICATE_WARN_DAYS = 30L

        /** A checkout makes several calls; above this one the answer feels slow at the till. */
        const val SLOW_GATEWAY_MS = 1_500L

        /** YuNet on a blank 320x320 frame; above this the detection lags behind the camera. */
        const val SLOW_DETECTOR_MS = 400L

        /** Below this share of the maximum volume a cue is not heard in a shop. */
        const val QUIET_PERCENT = 20
    }
}
