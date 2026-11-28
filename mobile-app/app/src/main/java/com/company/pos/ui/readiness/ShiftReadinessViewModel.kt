package com.company.pos.ui.readiness

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.ModelSelfTest
import com.company.pos.data.network.AdmissionProbe
import com.company.pos.data.network.ClockMonitor
import com.company.pos.data.network.ConnectionProbe
import com.company.pos.data.network.TerminalCertificate
import com.company.pos.data.network.WallClock
import com.company.pos.domain.TerminalSettings
import com.company.pos.domain.readiness.CameraProbe
import com.company.pos.domain.readiness.ItemResult
import com.company.pos.domain.readiness.ReadinessItem
import com.company.pos.domain.readiness.ReadinessReport
import com.company.pos.domain.readiness.ReadinessRules
import com.company.pos.domain.readiness.SoundObservation
import com.company.pos.domain.readiness.SoundProbe
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import timber.log.Timber

/** Everything the readiness check asks; each part is replaceable by a fake in tests. */
data class ReadinessProbes(
    val connection: ConnectionProbe,
    val certificate: TerminalCertificate,
    val admission: AdmissionProbe,
    val clock: ClockMonitor,
    val camera: CameraProbe,
    val models: suspend () -> ModelSelfTest,
    val sound: SoundProbe,
)

/** [results] fill in as the checks finish; [report] is there once all of them have. */
data class ReadinessState(
    val running: Boolean = false,
    val results: Map<ReadinessItem, ItemResult> = emptyMap(),
    val report: ReadinessReport? = null,
)

/**
 * One tap, five checks: the connection with mTLS and the certificates, the clock, the camera,
 * the face model and the sound, all at once, each within [itemTimeoutMs]. Nothing here touches a
 * payment, an enrollment or a face: the camera is opened and closed, the model runs on a blank
 * frame. The log gets the verdicts, never a value that could identify the device or a person.
 */
class ShiftReadinessViewModel(
    private val probes: ReadinessProbes,
    private val settings: () -> TerminalSettings,
    private val wallClock: WallClock,
    private val rules: ReadinessRules = ReadinessRules(),
    private val itemTimeoutMs: Long = ITEM_TIMEOUT_MS,
) : ViewModel() {
    private val mutable = MutableStateFlow(ReadinessState())

    val state: StateFlow<ReadinessState> = mutable.asStateFlow()

    fun run() {
        if (mutable.value.running) {
            return
        }

        val current = settings()

        mutable.value = ReadinessState(running = true)
        Timber.i("shift readiness started: lens=%s language=%s", current.cameraLens, current.language.tag)

        viewModelScope.launch {
            val results = ReadinessItem.entries.map { item -> async { measure(item, current) } }.awaitAll()
            val report = ReadinessReport(results, wallClock.now().epochSecond)

            mutable.update { it.copy(running = false, report = report) }
            Timber.i("shift readiness finished: verdict=%s", report.verdict)
        }
    }

    private suspend fun measure(
        item: ReadinessItem,
        current: TerminalSettings,
    ): ItemResult {
        val started = System.nanoTime()
        val result =
            try {
                withTimeoutOrNull(itemTimeoutMs) { check(item, current) } ?: rules.timedOut(item)
            } catch (error: CancellationException) {
                throw error
            } catch (error: RuntimeException) {
                Timber.e(error, "shift readiness check %s broke", item)
                rules.broken(item)
            }

        mutable.update { it.copy(results = it.results + (item to result)) }
        Timber.i(
            "shift readiness check: item=%s verdict=%s findings=%s in %d ms",
            item,
            result.verdict,
            result.findings.joinToString(",") { it.javaClass.simpleName },
            (System.nanoTime() - started) / NANOS_PER_MILLI,
        )

        return result
    }

    private suspend fun check(
        item: ReadinessItem,
        current: TerminalSettings,
    ): ItemResult =
        when (item) {
            ReadinessItem.CONNECTION -> {
                rules.connection(
                    check = probes.connection.check(),
                    clientCertificateNotAfter = probes.certificate.notAfter(),
                    admission = probes.admission.check(),
                    now = wallClock.now(),
                )
            }

            ReadinessItem.CLOCK -> {
                rules.clock(probes.clock.refresh())
            }

            ReadinessItem.CAMERA -> {
                rules.camera(current.cameraLens, probes.camera.check(current.cameraLens))
            }

            ReadinessItem.FACE_MODEL -> {
                rules.model(probes.models())
            }

            ReadinessItem.SOUND -> {
                rules.sound(
                    SoundObservation(
                        soundEnabled = current.soundEnabled,
                        language = current.language,
                        levels = probes.sound.levels(),
                        voice = if (current.voicePrompt) probes.sound.speak(current.language) else null,
                    ),
                )
            }
        }

    companion object {
        /** The speech engine is the slowest part: binding it and saying the phrase. */
        const val ITEM_TIMEOUT_MS = 12_000L

        private const val NANOS_PER_MILLI = 1_000_000L
    }
}
