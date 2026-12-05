package com.company.pos.ui.practice

import androidx.camera.core.ImageProxy
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.smile.SmileDetector
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.ai.smile.SmileProgress
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.MonotonicClock
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SystemMonotonicClock
import com.company.pos.ui.payment.FaceGuidance
import com.company.pos.ui.payment.FaceGuide
import com.company.pos.ui.payment.FaceHint
import com.company.pos.utils.CloseOnceImageProxy
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import timber.log.Timber

/**
 * The debug-only practice mode: the camera, the face oval and the guidance run without end, so
 * the operator can rehearse looking at the terminal, smiling, or holding up a photo, a screen or
 * a mask, and watch what the terminal and the server make of it. Nothing is ever charged and no
 * result screen interrupts: a confirmed smile is shown for [CONFIRMED_SHOW_MS] and measured again,
 * and while the server check is on, a best shot is sent for identification only (never a sale)
 * at most once every [CHECK_INTERVAL_MS]. A failure is shown as a line of text, never as a dialog.
 */
class PracticeViewModel(
    private val processor: FaceFrameProcessor,
    private val identifications: IdentificationRepository,
    private val monotonic: MonotonicClock = SystemMonotonicClock(),
    private val newRequestId: () -> String = { UUID.randomUUID().toString() },
) : ViewModel() {
    private val mutableState = MutableStateFlow(PracticeUiState())
    private val inFlight = AtomicBoolean(false)
    private val faceGuide = FaceGuide()
    private val rate = FrameRateMeter()
    private var detector = SmileDetector(SmileCheck.RELEASE.sensitivity.widening, SmileCheck.RELEASE.holdMs)
    private var mirrored = false
    private var active = false
    private var serverCheck = true
    private var checking = false
    private var nextCheckAtMs = 0L
    private var confirmedAtMs: Long? = null

    val state: StateFlow<PracticeUiState> = mutableState.asStateFlow()

    fun start(
        mirrored: Boolean,
        smile: SmileCheck,
    ) {
        this.mirrored = mirrored
        detector = SmileDetector(smile.sensitivity.widening, smile.holdMs)
        active = true
        confirmedAtMs = null
        nextCheckAtMs = 0L
        faceGuide.reset()
        rate.reset()
        processor.startNewTransaction()
        mutableState.value = PracticeUiState(check = if (serverCheck) PracticeCheck.Waiting else PracticeCheck.Off)
        Timber.i("practice mode started: server check=%s", serverCheck)
    }

    fun stop() {
        active = false
        Timber.i("practice mode stopped")
    }

    fun setServerCheck(enabled: Boolean) {
        serverCheck = enabled
        mutableState.update { it.copy(check = if (enabled) PracticeCheck.Waiting else PracticeCheck.Off) }
        Timber.i("practice server check=%s", enabled)
    }

    /** CameraX entry point. Every frame is closed exactly once, whatever happens. */
    fun onFrame(image: ImageProxy) {
        if (!active || !inFlight.compareAndSet(false, true)) {
            image.close()

            return
        }

        // Started atomically: a coroutine cancelled before it runs would skip its finally and keep
        // the frame, and CameraX delivers no further frame until it is closed.
        viewModelScope.launch(start = CoroutineStart.ATOMIC) {
            val frame = CloseOnceImageProxy(image)

            try {
                val wantsBestShot = serverCheck && !checking && monotonic.elapsedMillis() >= nextCheckAtMs
                val result =
                    try {
                        if (wantsBestShot) processor.processFrame(frame) else processor.trackFace(frame)
                    } finally {
                        frame.close()
                    }

                if (active) handle(result)
            } catch (error: CancellationException) {
                throw error
            } catch (error: RuntimeException) {
                Timber.e(error, "practice frame failed")
            } finally {
                inFlight.set(false)
            }
        }
    }

    private fun handle(result: PipelineResult) {
        val now = monotonic.elapsedMillis()

        rate.tick(now)

        when (result) {
            is PipelineResult.Completed -> {
                identify(result.capture)
            }

            is PipelineResult.FaceDetected -> {
                val guidance = faceGuide.follow(result, mirrored) as? FaceGuidance.Align

                follow(result, now, guidance)
            }

            PipelineResult.SeveralPeople -> {
                faceGuide.follow(result, mirrored)
                lose(PracticeFace.SEVERAL, FaceHint.ONE_PERSON)
            }

            PipelineResult.NoFaceDetected, PipelineResult.BlankFrame -> {
                faceGuide.follow(result, mirrored)
                lose(PracticeFace.NONE, hint = null)
            }
        }

        mutableState.update { it.copy(framesPerSecond = rate.perSecond(now)) }
    }

    private fun follow(
        result: PipelineResult.FaceDetected,
        now: Long,
        guidance: FaceGuidance.Align?,
    ) {
        val shownSince = confirmedAtMs

        if (shownSince != null && now - shownSince >= CONFIRMED_SHOW_MS) {
            confirmedAtMs = null
            detector.reset()
        }

        val progress =
            if (confirmedAtMs ==
                null
            ) {
                detector.offer(result.boundingBox.landmarks, now)
            } else {
                SmileProgress.CONFIRMED
            }

        if (progress == SmileProgress.CONFIRMED && confirmedAtMs == null) {
            confirmedAtMs = now
            Timber.i("practice smile confirmed")
        }

        mutableState.update {
            it.copy(
                face = guidance?.face ?: FaceGuide.track(result, mirrored),
                who = PracticeFace.ONE,
                hint = guidance?.hint,
                smile = if (confirmedAtMs != null) SmileMeter.CONFIRMED else detector.meter(),
                smileStatus =
                    when (progress) {
                        SmileProgress.CALIBRATING -> PracticeSmile.CALIBRATING
                        SmileProgress.WAITING -> PracticeSmile.WAITING
                        SmileProgress.CONFIRMED -> PracticeSmile.CONFIRMED
                    },
            )
        }
    }

    private fun lose(
        who: PracticeFace,
        hint: FaceHint?,
    ) {
        detector.reset()
        confirmedAtMs = null
        mutableState.update {
            it.copy(
                face = null,
                who = who,
                hint = hint,
                smile = SmileMeter.NONE,
                smileStatus = PracticeSmile.CALIBRATING,
            )
        }
    }

    /** Identification only, never a sale; the answer becomes a line on the screen. */
    private fun identify(capture: FaceCapture) {
        if (checking || !serverCheck || monotonic.elapsedMillis() < nextCheckAtMs) return

        checking = true
        mutableState.update { it.copy(check = PracticeCheck.Checking) }

        val requestId = newRequestId()

        Timber.i("practice identification sent: request=%s", requestId)
        viewModelScope.launch {
            val outcome = identifications.identify(capture, requestId)

            Timber.i("practice identification answered: request=%s outcome=%s", requestId, outcome::class.simpleName)
            checking = false
            nextCheckAtMs = monotonic.elapsedMillis() + CHECK_INTERVAL_MS
            processor.startNewTransaction()

            if (serverCheck) {
                mutableState.update { it.copy(check = outcome.toCheck()) }
            }
        }
    }

    private fun IdentificationOutcome.toCheck(): PracticeCheck =
        when (this) {
            is IdentificationOutcome.Matched -> PracticeCheck.Matched(customer.userId.takeLast(REFERENCE_CHARS))
            IdentificationOutcome.NotFound -> PracticeCheck.NotFound
            IdentificationOutcome.Ambiguous -> PracticeCheck.Ambiguous
            is IdentificationOutcome.Refused -> PracticeCheck.Refused(reason)
        }

    companion object {
        /** How long "smile confirmed" stays before the smile is measured again. */
        const val CONFIRMED_SHOW_MS = 2_000L

        /** The pause after a server answer before the next best shot is sent. */
        const val CHECK_INTERVAL_MS = 4_000L

        private const val REFERENCE_CHARS = 8
    }
}

/** Frames analysed per second over the last [windowMs], from the times they were handled. */
class FrameRateMeter(
    private val windowMs: Long = DEFAULT_WINDOW_MS,
) {
    private val times = ArrayDeque<Long>()

    fun tick(nowMs: Long) {
        times.addLast(nowMs)

        while (times.isNotEmpty() && nowMs - times.first() > windowMs) times.removeFirst()
    }

    /** Null until two frames span some time; then frames per second within the window. */
    fun perSecond(nowMs: Long): Float? {
        if (times.size < 2) return null

        val span = nowMs - times.first()

        return if (span <= 0L) null else (times.size - 1) * MILLIS_PER_SECOND / span
    }

    fun reset() {
        times.clear()
    }

    private companion object {
        const val DEFAULT_WINDOW_MS = 2_000L
        const val MILLIS_PER_SECOND = 1_000f
    }
}
