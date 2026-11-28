package com.company.pos.testing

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
import com.company.pos.domain.readiness.SoundLevels
import com.company.pos.domain.readiness.SoundProbe
import com.company.pos.domain.readiness.VoiceCheck
import com.company.pos.ui.readiness.ReadinessProbes
import com.company.pos.ui.readiness.ShiftReadinessViewModel
import java.time.Instant

/** A readiness model whose every probe answers "fine": a terminal ready for its shift. */
fun passingReadiness(
    clock: FixedWallClock = FixedWallClock(),
    settings: () -> TerminalSettings = { TerminalSettings() },
): ShiftReadinessViewModel {
    val yearAhead: Instant = clock.now().plusSeconds(400L * 86_400)

    return ShiftReadinessViewModel(
        probes =
            ReadinessProbes(
                connection =
                    object : ConnectionProbe {
                        override suspend fun check() = ConnectionCheck.Reachable(200, 40, yearAhead)
                    },
                certificate = { yearAhead },
                admission =
                    object : AdmissionProbe {
                        override suspend fun check() = AdmissionCheck.Admitted
                    },
                clock = StaticClockMonitor().apply { next = ClockStatus.InSync(1) },
                camera =
                    object : CameraProbe {
                        override suspend fun check(lens: CameraLens) = CameraCheck.Opened(150)
                    },
                models = { ModelSelfTest(detectorLoaded = true, detectorRanMs = 80, livenessLoaded = true) },
                sound =
                    object : SoundProbe {
                        override fun levels() = SoundLevels(cuePercent = 80, voicePercent = 60)

                        override suspend fun speak(language: AppLanguage) = VoiceCheck.Spoken
                    },
            ),
        settings = settings,
        wallClock = clock,
    )
}
