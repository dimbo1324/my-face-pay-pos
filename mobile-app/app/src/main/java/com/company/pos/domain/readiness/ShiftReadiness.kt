package com.company.pos.domain.readiness

import com.company.pos.data.network.ConnectionProblem
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens

/** The five things the shift-readiness check looks at, in the order the screen shows them. */
enum class ReadinessItem {
    CONNECTION,
    CLOCK,
    CAMERA,
    FACE_MODEL,
    SOUND,
}

/** How one check ended; the order is the severity, so the worst of several is their maximum. */
enum class Verdict {
    PASS,
    WARN,
    FAIL,
}

/**
 * One observation of a check, in the words a cashier needs. It carries numbers and names only:
 * never a certificate, a key, a host name or anything about a person.
 */
sealed interface Finding {
    val verdict: Verdict

    data class GatewayReachable(
        val latencyMs: Long,
        override val verdict: Verdict,
    ) : Finding

    data class GatewayFailed(
        val problem: ConnectionProblem,
        val httpStatus: Int?,
    ) : Finding {
        override val verdict = Verdict.FAIL
    }

    data object ClientCertificateMissing : Finding {
        override val verdict = Verdict.FAIL
    }

    /** [daysLeft] is zero or less once the certificate has expired. */
    data class ClientCertificateValid(
        val daysLeft: Long,
        override val verdict: Verdict,
    ) : Finding

    data class GatewayCertificateValid(
        val daysLeft: Long,
        override val verdict: Verdict,
    ) : Finding

    /** The handshake gave no certificate to read (a plain-HTTP debug build): nothing is claimed. */
    data object GatewayCertificateUnread : Finding {
        override val verdict = Verdict.WARN
    }

    data object TerminalAdmitted : Finding {
        override val verdict = Verdict.PASS
    }

    data object TerminalUnknown : Finding {
        override val verdict = Verdict.FAIL
    }

    data object TerminalBlocked : Finding {
        override val verdict = Verdict.FAIL
    }

    /** The gateway refused the signed request itself (status 400: clock, nonce or headers). */
    data class TerminalRequestRefused(
        val httpStatus: Int,
    ) : Finding {
        override val verdict = Verdict.FAIL
    }

    /** The gateway gave no answer that tells (404 or 503), so registration is not confirmed. */
    data class TerminalUnverified(
        val httpStatus: Int,
    ) : Finding {
        override val verdict = Verdict.WARN
    }

    data class ClockInSync(
        val skewSeconds: Long,
    ) : Finding {
        override val verdict = Verdict.PASS
    }

    data class ClockSkewed(
        val skewSeconds: Long,
    ) : Finding {
        override val verdict = Verdict.FAIL
    }

    data object ClockUnmeasured : Finding {
        override val verdict = Verdict.FAIL
    }

    data class CameraOpened(
        val lens: CameraLens,
        val openMs: Long,
    ) : Finding {
        override val verdict = Verdict.PASS
    }

    data object CameraPermissionMissing : Finding {
        override val verdict = Verdict.FAIL
    }

    data class CameraNotFound(
        val lens: CameraLens,
    ) : Finding {
        override val verdict = Verdict.FAIL
    }

    data class CameraFailed(
        val lens: CameraLens,
        val reason: CameraFailure,
    ) : Finding {
        override val verdict = Verdict.FAIL
    }

    data class DetectorRan(
        val inferenceMs: Long,
        override val verdict: Verdict,
    ) : Finding

    data object DetectorMissing : Finding {
        override val verdict = Verdict.FAIL
    }

    data object DetectorFailed : Finding {
        override val verdict = Verdict.FAIL
    }

    /**
     * The on-device liveness hint is optional by design: without MiniFASNet the server decides
     * liveness alone (`LivenessDetector`), so the payment still works, only without the hint.
     */
    data object LivenessModelMissing : Finding {
        override val verdict = Verdict.WARN
    }

    data object SoundOff : Finding {
        override val verdict = Verdict.WARN
    }

    data class CueVolume(
        val percent: Int,
        override val verdict: Verdict,
    ) : Finding

    data class VoiceSpoken(
        val language: AppLanguage,
    ) : Finding {
        override val verdict = Verdict.PASS
    }

    data class VoiceUnavailable(
        val language: AppLanguage,
        val reason: VoiceFailure,
    ) : Finding {
        override val verdict = Verdict.WARN
    }

    data object VoiceOff : Finding {
        override val verdict = Verdict.PASS
    }

    data object TimedOut : Finding {
        override val verdict = Verdict.FAIL
    }

    /** The check itself broke; the log has the exception. */
    data object CheckError : Finding {
        override val verdict = Verdict.FAIL
    }
}

/** Why the camera did not open. */
enum class CameraFailure {
    IN_USE,
    DISABLED,
    DEVICE_ERROR,
    DISCONNECTED,
    OTHER,
}

/** Why the test phrase was not heard. */
enum class VoiceFailure {
    NO_ENGINE,
    NO_LANGUAGE,
    NOT_SPOKEN,

    /** Spoken, but on a stream turned all the way down. */
    MUTED,
}

/** The outcome of one item: its verdict is the worst of its findings. */
data class ItemResult(
    val item: ReadinessItem,
    val findings: List<Finding>,
) {
    init {
        require(findings.isNotEmpty()) { "A check result needs at least one finding" }
    }

    val verdict: Verdict get() = findings.maxOf { it.verdict }
}

/** Every item checked once; the terminal is ready for a shift when nothing failed. */
data class ReadinessReport(
    val results: List<ItemResult>,
    val finishedAtEpochSecond: Long,
) {
    val verdict: Verdict get() = results.maxOfOrNull { it.verdict } ?: Verdict.FAIL
}
