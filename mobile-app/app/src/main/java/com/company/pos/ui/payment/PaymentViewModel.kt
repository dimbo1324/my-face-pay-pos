package com.company.pos.ui.payment

import androidx.camera.core.ImageProxy
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.CameraWatchdog
import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.smile.SmileDetector
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.ai.smile.SmileOutcome
import com.company.pos.ai.smile.SmileProgress
import com.company.pos.ai.smile.SmileSummary
import com.company.pos.data.network.ClockMonitor
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.StaticClockMonitor
import com.company.pos.data.network.WallClock
import com.company.pos.data.pending.PendingPaymentStore
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.data.repository.PaymentRepository
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.ApprovedSaleListener
import com.company.pos.domain.CustomerReference
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.Money
import com.company.pos.domain.MonotonicClock
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.PaymentId
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.RefusalReason
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SystemMonotonicClock
import com.company.pos.domain.VoidOutcome
import com.company.pos.ui.feedback.SilentVoicePrompter
import com.company.pos.ui.feedback.VoicePrompt
import com.company.pos.ui.feedback.VoicePrompter
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.utils.CloseOnceImageProxy
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.DelicateCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import timber.log.Timber

/** An identified customer whose payment waits for a smile, with what the charge will need. */
private class SmileWait(
    val customer: CustomerReference,
    val amount: Money?,
    val identificationId: String,
    val detector: SmileDetector,
)

/**
 * One face checkout: frames → alignment hints → best shot → server decision → charge → result.
 * The sale is sent exactly once per matched identification, and is written to [pendingPayments]
 * first: a sale whose outcome is not final stays there, and [resume] asks the gateway about it
 * under the same request id instead of charging again. The screen is closed through [events];
 * the terminal decides what comes next.
 *
 * The view model owns [voice] and releases it when it is cleared. [monotonic] times every
 * attempt for the `PaymentTiming` log line (see [PaymentAttemptTimer]).
 */
class PaymentViewModel(
    private val processor: FaceFrameProcessor,
    private val identifications: IdentificationRepository,
    private val payments: PaymentRepository,
    private val pendingPayments: PendingPaymentStore,
    private val clock: WallClock,
    private val timing: PaymentTiming = PaymentTiming(),
    /** Production passes the gateway monitor; the default measures nothing and blocks nothing. */
    private val clockMonitor: ClockMonitor = StaticClockMonitor(),
    private val voice: VoicePrompter = SilentVoicePrompter,
    private val monotonic: MonotonicClock = SystemMonotonicClock(),
    /** Told of every approval shown, for the demo receipt; called after the result is on screen. */
    private val receipts: ApprovedSaleListener = ApprovedSaleListener.NONE,
    private val newTransactionId: () -> String = { UUID.randomUUID().toString() },
) : ViewModel() {
    private val mutableState = MutableStateFlow(PaymentUiState())
    private val eventChannel = Channel<PaymentEvent>(Channel.BUFFERED)
    private val faceGuide = FaceGuide()
    private val inFlight = AtomicBoolean(false)
    private var transactionId: String = newTransactionId()
    private var mirrored = true
    private var timeoutJob: Job? = null
    private var saleRequestId: String? = null
    private var approvedPayment: PaymentId? = null
    private var voidRequestId: String? = null
    private var identificationLookup: Deferred<IdentificationOutcome>? = null
    private var smile: SmileCheck = SmileCheck.RELEASE
    private var flow: PaymentFlow = PaymentFlow.DEFAULT
    private var oneStep: OneStepSession? = null
    private var smileWait: SmileWait? = null
    private var smileDeadline: Job? = null
    private val attemptTimer = PaymentAttemptTimer(monotonic)
    private val cameraWatchdog = CameraWatchdog(monotonic, timing.cameraBlankTimeoutMs)
    private var voiceEnabled = false
    private var voiceLanguage = AppLanguage.DEFAULT
    private var prompting = false

    /** False while the clock is known to be wrong and not yet re-measured: no face is sent. */
    @Volatile
    private var framesAllowed = true

    /** Counts the attempts, so that an answer meant for an earlier one is recognised and dropped. */
    @Volatile
    private var attempt = 0

    @Volatile
    private var active = false

    val state: StateFlow<PaymentUiState> = mutableState.asStateFlow()

    val events: Flow<PaymentEvent> = eventChannel.receiveAsFlow()

    fun begin(
        amount: Money,
        mirrored: Boolean,
        smile: SmileCheck = SmileCheck.RELEASE,
        flow: PaymentFlow = PaymentFlow.DEFAULT,
    ) {
        this.mirrored = mirrored
        this.smile = smile
        this.flow = flow

        if (active) {
            Timber.i("checkout already running, begin ignored: request=%s", transactionId)

            return
        }

        startAttempt(amount)
    }

    /**
     * Whether the identified customer also hears the smile prompt, and in which language. Read
     * when the prompt is due, so a language chosen during the checkout is the one spoken.
     */
    fun setVoicePrompt(
        enabled: Boolean,
        language: AppLanguage,
    ) {
        voiceEnabled = enabled
        voiceLanguage = language
    }

    /**
     * Continues an unresolved sale from a previous run: the same request is sent again and the
     * gateway answers from the stored result. Nothing new is identified or charged.
     */
    fun resume(
        pending: PendingPayment,
        mirrored: Boolean,
    ) {
        this.mirrored = mirrored

        if (active) {
            Timber.i("checkout already running, resume ignored: request=%s", pending.request.requestId)

            return
        }

        resetForAttempt(pending.request.identificationRequestId)
        saleRequestId = pending.request.requestId
        mutableState.value = PaymentUiState(amount = pending.amount, phase = Phase.Resuming)
        active = true
        attemptTimer.start(transactionId)
        Timber.w(
            "resuming an unresolved payment: request=%s age_seconds=%d",
            pending.request.requestId,
            clock.now().epochSecond - pending.createdAtEpochSeconds,
        )

        viewModelScope.launch { settle(pending.request, displayName = null) }
    }

    fun retry() {
        val amount = mutableState.value.amount ?: return
        val phase = mutableState.value.phase

        if (phase.holdsCharge || (phase is Phase.Failure && phase.reason.needsVerification)) {
            Timber.w("checkout retry refused, the charge needs the cashier: request=%s", transactionId)

            return
        }

        Timber.i("checkout retry: request=%s", transactionId)
        startAttempt(amount)
    }

    fun cancel() {
        if (isChargeLocked("cancel")) {
            return
        }

        Timber.i("checkout cancelled: request=%s phase=%s", transactionId, mutableState.value.phase)
        close(PaymentEvent.Closed(paid = false))
    }

    /** The customer or cashier chooses card, phone or QR instead of the face. */
    fun payAnotherWay() {
        if (isChargeLocked("pay another way")) {
            return
        }

        Timber.i("pay another way requested: request=%s phase=%s", transactionId, mutableState.value.phase)
        close(PaymentEvent.ClassicPaymentRequested)
    }

    /** Skips the success countdown: the cashier starts the next sale right away. */
    fun completeSale() {
        if (active && mutableState.value.phase is Phase.Success) {
            Timber.i("next sale requested: request=%s", transactionId)
            close(PaymentEvent.Closed(paid = true))
        }
    }

    /**
     * Cancels an approved sale. Sent at most once per sale, and only while the approval is on
     * screen; the outcome is shown either way and an unconfirmed void is never taken for success.
     */
    fun voidPayment() {
        val payment = approvedPayment

        if (!active || payment == null || mutableState.value.phase !is Phase.Success || voidRequestId != null) {
            return
        }

        val requestId = newTransactionId()

        voidRequestId = requestId
        timeoutJob?.cancel()
        mutableState.update { it.copy(phase = Phase.Voiding) }
        Timber.i("void requested: request=%s payment_request=%s", requestId, saleRequestId)

        viewModelScope.launch {
            val outcome =
                try {
                    payments.cancel(payment, requestId)
                } catch (error: CancellationException) {
                    throw error
                } catch (error: RuntimeException) {
                    Timber.e(error, "void failed unexpectedly: request=%s", requestId)
                    VoidOutcome.NotConfirmed
                }

            showResult(PaymentOutcome.toPhase(outcome, payment))
        }
    }

    /** CameraX entry point. Every frame is closed exactly once, whatever happens. */
    @OptIn(DelicateCoroutinesApi::class)
    fun onFrame(image: ImageProxy) {
        if (!active || !framesAllowed || !mutableState.value.phase.acceptsFrames ||
            !inFlight.compareAndSet(false, true)
        ) {
            image.close()

            return
        }

        val mine = attempt

        // Started atomically: a coroutine cancelled before it runs would skip its finally and keep
        // the frame, and CameraX delivers no further frame until it is closed.
        viewModelScope.launch(start = CoroutineStart.ATOMIC) {
            val frame = CloseOnceImageProxy(image)

            try {
                // The camera buffer goes back as soon as the frame is read, not after the network
                // calls a completed capture leads to: those take hundreds of milliseconds.
                val tracking =
                    if (flow == PaymentFlow.ONE_STEP) {
                        oneStep?.bestShotTaken == true
                    } else {
                        mutableState.value.phase == Phase.ConfirmSmile
                    }
                val result =
                    try {
                        if (tracking) processor.trackFace(frame) else processor.processFrame(frame)
                    } finally {
                        frame.close()
                    }

                handle(result, mine)
            } catch (error: CancellationException) {
                throw error
            } catch (error: RuntimeException) {
                Timber.e(error, "frame processing failed: request=%s", transactionId)

                if (mine == attempt) {
                    showResult(Phase.Failure(FailureReason.UNKNOWN))
                }
            } finally {
                inFlight.set(false)
            }
        }
    }

    private suspend fun handle(
        result: PipelineResult,
        mine: Int,
    ) {
        if (mine != attempt || !active || !mutableState.value.phase.acceptsFrames) {
            return
        }

        if (flow == PaymentFlow.ONE_STEP) {
            handleOneStep(result, mine)

            return
        }

        if (mutableState.value.phase == Phase.ConfirmSmile) {
            watchSmile(result)

            return
        }

        if (cameraWatchdog.observe(result)) {
            cameraUnavailable()

            return
        }

        if (result is PipelineResult.Completed) {
            identify(result.capture, mine)

            return
        }

        faceGuide.follow(result, mirrored)?.let(::showGuidance)
    }

    private fun newOneStepSession() {
        oneStep =
            if (flow == PaymentFlow.ONE_STEP) {
                OneStepSession(transactionId, mutableState.value.amount, smile, monotonic)
            } else {
                null
            }
    }

    /**
     * One live session: the face is aligned and its smile watched from the first frame, while the
     * best shot is collected and the server identifies without holding the frames back.
     */
    private suspend fun handleOneStep(
        result: PipelineResult,
        mine: Int,
    ) {
        val session = oneStep ?: return

        if (cameraWatchdog.observe(result)) {
            cameraUnavailable()

            return
        }

        if (result is PipelineResult.Completed) {
            acceptBestShot(result.capture, session, mine)

            return
        }

        val guidance = faceGuide.follow(result, mirrored)

        when (val frame = session.observe(result)) {
            is OneStepFrame.Restart -> {
                restartAttempt(frame.reason)
            }

            is OneStepFrame.FaceChanged -> {
                logSmileDecision(session.identificationId, frame.summary)
                stopPrompt()
                guidance?.let(::showGuidance)
                mutableState.update { it.copy(smile = session.meter()) }
            }

            is OneStepFrame.Face -> {
                followFace(session, frame, guidance)
            }

            OneStepFrame.Ignored -> {
                Timber.d("frame without landmarks ignored: request=%s", session.identificationId)
            }
        }
    }

    private suspend fun followFace(
        session: OneStepSession,
        frame: OneStepFrame.Face,
        guidance: FaceGuidance?,
    ) {
        val aligned = guidance is FaceGuidance.Align && guidance.hint == null
        val smiling =
            session.smileRequired &&
                (session.smileConfirmed || (aligned && frame.progress != SmileProgress.CALIBRATING))

        if (smiling) {
            mutableState.update { it.copy(phase = Phase.ConfirmSmile, face = guidance?.face, smile = session.meter()) }

            if (!session.prompted) {
                session.prompted = true
                promptSmile(session.identificationId)
            }
        } else {
            guidance?.let(::showGuidance)
            mutableState.update { it.copy(smile = session.meter()) }
        }

        if (frame.confirmedNow) {
            smileConfirmedInOneStep(session)
        }
    }

    private suspend fun smileConfirmedInOneStep(session: OneStepSession) {
        logSmileDecision(session.identificationId, session.summary(SmileOutcome.CONFIRMED))
        smileDeadline?.cancel()
        stopPrompt()
        Timber.i("smile confirmed: request=%s", session.identificationId)
        attemptTimer.smileConfirmed()

        if (session.chargeable) {
            charge(requireNotNull(session.customer), session.amount, session.identificationId)
        } else if (session.bestShotTaken) {
            mutableState.update { it.copy(phase = Phase.Processing, face = null) }
        }
    }

    private fun acceptBestShot(
        capture: FaceCapture,
        session: OneStepSession,
        mine: Int,
    ) {
        faceGuide.reset()
        session.bestShotAccepted()
        Timber.i("best shot accepted, identifying while the smile is watched: request=%s", session.identificationId)
        attemptTimer.bestShotSent()

        if (session.smileConfirmed) {
            mutableState.update { it.copy(phase = Phase.Processing, face = null) }
        }

        val lookup = viewModelScope.async { identifications.identify(capture, session.identificationId) }

        identificationLookup = lookup
        viewModelScope.launch { receiveIdentification(lookup, session, mine) }
    }

    private suspend fun receiveIdentification(
        lookup: Deferred<IdentificationOutcome>,
        session: OneStepSession,
        mine: Int,
    ) {
        val outcome =
            try {
                lookup.await()
            } catch (error: CancellationException) {
                throw error
            } catch (error: RuntimeException) {
                Timber.e(error, "identification failed unexpectedly: request=%s", session.identificationId)

                if (mine == attempt && active) {
                    showResult(Phase.Failure(FailureReason.UNKNOWN))
                }

                return
            }

        if (mine != attempt || !active) {
            Timber.w("identification answer of an earlier attempt dropped: request=%s", session.identificationId)

            return
        }

        attemptTimer.identified()

        if (outcome is IdentificationOutcome.Matched) {
            session.matched(outcome.customer)
            matchedInOneStep(session, mine)
        } else if (outcome is IdentificationOutcome.Refused && outcome.reason == RefusalReason.REPLAYED) {
            showResult(replayedPhase(outcome, mine))
        } else {
            showResult(PaymentOutcome.toPhase(outcome))
        }
    }

    private suspend fun matchedInOneStep(
        session: OneStepSession,
        mine: Int,
    ) {
        if (session.chargeable) {
            charge(requireNotNull(session.customer), session.amount, session.identificationId)

            return
        }

        Timber.i(
            "identified, waiting for the smile: request=%s sensitivity=%s",
            session.identificationId,
            smile.sensitivity,
        )
        smileDeadline?.cancel()
        smileDeadline =
            viewModelScope.launch {
                delay(timing.smileTimeoutMs)

                if (mine == attempt && oneStep === session && !session.smileConfirmed) {
                    logSmileDecision(session.identificationId, session.summary(SmileOutcome.WINDOW_EXPIRED))
                    Timber.i("no smile in time, nothing charged: request=%s", session.identificationId)
                    showResult(Phase.Failure(FailureReason.SMILE_MISSING))
                }
            }
    }

    /** The smile that pays must come from the face that was identified: anything else begins again. */
    private fun restartAttempt(reason: RestartReason) {
        val amount = mutableState.value.amount

        Timber.i("attempt starts over: request=%s reason=%s", transactionId, reason)
        resetForAttempt(newTransactionId())
        mutableState.value = PaymentUiState(amount = amount)
        attemptTimer.start(transactionId)
        newOneStepSession()
    }

    /** Nothing was sent: no face has reached the network and nothing is charged. */
    private fun cameraUnavailable() {
        Timber.w(
            "camera delivers only blank frames, nothing sent or charged: request=%s blank_timeout_ms=%d",
            transactionId,
            timing.cameraBlankTimeoutMs,
        )
        showResult(Phase.Failure(FailureReason.CAMERA_UNAVAILABLE))
    }

    private fun showGuidance(guidance: FaceGuidance) {
        val phase =
            when (guidance) {
                FaceGuidance.NoFace -> Phase.WaitingForFace
                is FaceGuidance.Align -> Phase.Aligning(guidance.hint)
            }

        mutableState.update { it.copy(phase = phase, face = guidance.face) }
    }

    private suspend fun identify(
        capture: FaceCapture,
        mine: Int,
    ) {
        // What this attempt is, taken now: by the time the gateway answers, the cashier may have
        // cancelled and started another sale with another amount and another request id.
        val identificationId = transactionId
        val amount = mutableState.value.amount

        faceGuide.reset()
        mutableState.update { it.copy(phase = Phase.Processing, face = null) }
        Timber.i("best shot accepted, identifying: request=%s", identificationId)
        attemptTimer.bestShotSent()

        val lookup = viewModelScope.async { identifications.identify(capture, identificationId) }

        identificationLookup = lookup

        val outcome = lookup.await()

        if (mine != attempt || !active) {
            Timber.w("identification answer of an earlier attempt dropped: request=%s", identificationId)

            return
        }

        attemptTimer.identified()

        if (outcome is IdentificationOutcome.Matched && smile.required) {
            awaitSmile(outcome.customer, amount, identificationId, mine)
        } else if (outcome is IdentificationOutcome.Matched) {
            charge(outcome.customer, amount, identificationId)
        } else if (outcome is IdentificationOutcome.Refused && outcome.reason == RefusalReason.REPLAYED) {
            showResult(replayedPhase(outcome, mine))
        } else {
            showResult(PaymentOutcome.toPhase(outcome))
        }
    }

    /**
     * Asks the identified customer to smile. Nothing is charged until the smile is confirmed; no
     * smile within [PaymentTiming.smileTimeoutMs] ends the attempt without a charge.
     */
    private fun awaitSmile(
        customer: CustomerReference,
        amount: Money?,
        identificationId: String,
        mine: Int,
    ) {
        smileWait =
            SmileWait(customer, amount, identificationId, SmileDetector(smile.sensitivity.widening, smile.holdMs))
        mutableState.update { it.copy(phase = Phase.ConfirmSmile, face = null) }
        Timber.i("identified, waiting for the smile: request=%s sensitivity=%s", identificationId, smile.sensitivity)
        promptSmile(identificationId)
        smileDeadline?.cancel()
        smileDeadline =
            viewModelScope.launch {
                delay(timing.smileTimeoutMs)

                val expired = smileWait

                if (mine == attempt && expired != null) {
                    logSmileDecision(expired.identificationId, expired.detector.summary(SmileOutcome.WINDOW_EXPIRED))
                    smileWait = null
                    stopPrompt()
                    Timber.i("no smile in time, nothing charged: request=%s", identificationId)
                    showResult(Phase.Failure(FailureReason.SMILE_MISSING))
                }
            }
    }

    /**
     * Follows the face while the smile is awaited. A lost face or a second person starts the
     * measurement over, so the smile that pays comes from the face that was just watched.
     */
    private suspend fun watchSmile(result: PipelineResult) {
        val wait = smileWait ?: return

        when (result) {
            is PipelineResult.FaceDetected -> {
                mutableState.update { it.copy(face = FaceGuide.track(result, mirrored)) }

                if (wait.detector.offer(result.boundingBox.landmarks, monotonic.elapsedMillis()) ==
                    SmileProgress.CONFIRMED
                ) {
                    logSmileDecision(wait.identificationId, wait.detector.summary(SmileOutcome.CONFIRMED))
                    smileWait = null
                    smileDeadline?.cancel()
                    stopPrompt()
                    Timber.i("smile confirmed: request=%s", wait.identificationId)
                    attemptTimer.smileConfirmed()
                    charge(wait.customer, wait.amount, wait.identificationId)
                }
            }

            PipelineResult.NoFaceDetected, PipelineResult.BlankFrame, PipelineResult.SeveralPeople -> {
                logSmileDecision(wait.identificationId, wait.detector.summary(SmileOutcome.FACE_CHANGED))
                wait.detector.reset()
                stopPrompt()
                mutableState.update { it.copy(face = null) }
            }

            is PipelineResult.Completed -> {
                Timber.w("best shot ignored while the smile is awaited: request=%s", wait.identificationId)
            }
        }
    }

    /** One line with relative numbers only: never a ratio, a landmark or the customer's id. */
    private fun logSmileDecision(
        identificationId: String,
        summary: SmileSummary,
    ) {
        val outcome = summary.outcome

        if (outcome == SmileOutcome.FACE_CHANGED && summary.neutralFrames == 0) {
            return
        }

        Timber.i(
            "smile decision: request=%s sensitivity=%s %s",
            identificationId,
            smile.sensitivity,
            summary.toLogText(),
        )
    }

    /** Says "smile to pay" once per identification, when the voice prompt is on. */
    private fun promptSmile(identificationId: String) {
        if (!voiceEnabled) {
            Timber.d("voice prompt off: request=%s", identificationId)

            return
        }

        prompting = voice.speak(VoicePrompt.SMILE_TO_PAY, voiceLanguage)

        if (!prompting) {
            Timber.w("voice prompt not heard, the cue sound stands alone: request=%s", identificationId)
        }
    }

    private fun stopPrompt() {
        if (prompting) {
            prompting = false
            voice.stop()
        }
    }

    /**
     * The gateway answers a timestamp outside its window with the same refusal as a repeated
     * nonce. When the terminal's clock is the cause, saying so is the difference between a
     * cashier who fixes the date and one who tries again forever.
     */
    private suspend fun replayedPhase(
        outcome: IdentificationOutcome,
        mine: Int,
    ): Phase {
        val status = clockMonitor.refresh()

        return if (mine == attempt && status is ClockStatus.Skewed) {
            Phase.Failure(FailureReason.CLOCK_WRONG)
        } else {
            PaymentOutcome.toPhase(outcome)
        }
    }

    /**
     * Measures the clock against the gateway's when an attempt starts. A clock already known to
     * be wrong holds the frames back until the new measurement says otherwise, so no face is sent
     * to be refused; a wrong clock found now ends the attempt with an explanation.
     */
    private fun checkClock() {
        val mine = attempt

        framesAllowed = clockMonitor.status.value !is ClockStatus.Skewed

        viewModelScope.launch {
            val fresh = clockMonitor.refresh()

            if (mine != attempt || !active) {
                return@launch
            }

            if (fresh is ClockStatus.Skewed) {
                if (mutableState.value.phase.acceptsFrames) {
                    showResult(Phase.Failure(FailureReason.CLOCK_WRONG))
                }
            } else {
                framesAllowed = true
            }
        }
    }

    private suspend fun charge(
        customer: CustomerReference,
        amount: Money?,
        identificationId: String,
    ) {
        if (!active || amount == null || saleRequestId != null) {
            Timber.w("charge skipped: request=%s active=%s", identificationId, active)

            return
        }

        val request = SaleRequest(newTransactionId(), identificationId, amount)

        saleRequestId = request.requestId
        mutableState.update { it.copy(phase = Phase.Paying, face = null, smile = SmileMeter.NONE) }
        Timber.i("charging the identified customer: request=%s identification=%s", request.requestId, identificationId)

        if (!persistBeforeSending(request)) {
            showResult(Phase.Failure(FailureReason.UNAVAILABLE))

            return
        }

        settle(request, customer.displayName)
    }

    private suspend fun persistBeforeSending(request: SaleRequest): Boolean {
        val saved =
            try {
                pendingPayments.save(PendingPayment(request, clock.now().epochSecond))
            } catch (error: CancellationException) {
                throw error
            } catch (error: RuntimeException) {
                Timber.e(error, "pending payment could not be saved: request=%s", request.requestId)
                false
            }

        if (!saved) {
            Timber.e("sale not sent, its attempt could not be persisted: request=%s", request.requestId)
        }

        return saved
    }

    private suspend fun settle(
        request: SaleRequest,
        displayName: String?,
    ) {
        attemptTimer.paymentSent()

        val outcome =
            try {
                payments.pay(request)
            } catch (error: CancellationException) {
                throw error
            } catch (error: RuntimeException) {
                Timber.e(error, "payment failed unexpectedly: request=%s", request.requestId)
                SaleOutcome.NotConfirmed
            }

        attemptTimer.paymentAnswered()

        if (outcome is SaleOutcome.Approved) {
            approvedPayment = outcome.paymentId
        }

        val shown = showResult(PaymentOutcome.toPhase(outcome, displayName))

        if (shown && outcome is SaleOutcome.Approved) {
            receipts.approved(request.amount, outcome.paymentId)
        }

        if (shown && outcome !is SaleOutcome.NotConfirmed) {
            forgetPending(request.requestId)
        } else {
            Timber.w("payment attempt stays pending: request=%s shown=%s", request.requestId, shown)
        }
    }

    private suspend fun forgetPending(requestId: String) {
        try {
            if (!pendingPayments.clear(requestId)) {
                Timber.e("pending payment stays stored, the next start asks about it again: request=%s", requestId)
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: RuntimeException) {
            Timber.e(error, "pending payment could not be cleared: request=%s", requestId)
        }
    }

    private fun isChargeLocked(action: String): Boolean {
        val locked = mutableState.value.phase.holdsCharge

        if (locked) {
            Timber.w("%s refused while a charge is held: request=%s", action, transactionId)
        }

        return locked
    }

    private fun showResult(phase: Phase): Boolean {
        if (!active) {
            Timber.w(
                "result after the checkout was closed ignored: request=%s phase=%s",
                transactionId,
                phase.javaClass.simpleName,
            )

            return false
        }

        clearSmileWait()
        mutableState.update { it.copy(phase = phase, face = null, smile = SmileMeter.NONE) }
        Timber.i("checkout result: request=%s phase=%s", transactionId, phase.javaClass.simpleName)
        PaymentAttemptTimer.outcomeOf(phase)?.let(attemptTimer::finish)

        val paid = phase is Phase.Success
        val hold =
            when {
                paid -> timing.successHoldMs
                phase is Phase.Failure && phase.reason.needsVerification -> null
                else -> timing.failureTimeoutMs
            }

        timeoutJob?.cancel()
        timeoutJob =
            hold?.let {
                viewModelScope.launch {
                    delay(it)
                    close(PaymentEvent.Closed(paid))
                }
            }

        return true
    }

    private fun clearSmileWait() {
        smileDeadline?.cancel()
        smileDeadline = null
        smileWait = null
        oneStep = null
        stopPrompt()
    }

    /** Drops what an earlier attempt still has in flight before it can reach this one. */
    private fun abandonAttempt() {
        attempt += 1
        identificationLookup?.cancel()
        identificationLookup = null
        clearSmileWait()
    }

    private fun resetForAttempt(identificationRequestId: String) {
        abandonAttempt()
        timeoutJob?.cancel()
        faceGuide.reset()
        cameraWatchdog.reset()
        processor.startNewTransaction()
        transactionId = identificationRequestId
        saleRequestId = null
        approvedPayment = null
        voidRequestId = null
    }

    private fun startAttempt(amount: Money) {
        resetForAttempt(newTransactionId())
        mutableState.value = PaymentUiState(amount = amount)
        active = true
        Timber.i(
            "checkout started: request=%s currency=%s flow=%s",
            transactionId,
            amount.currency.code,
            flow,
        )
        attemptTimer.start(transactionId)
        newOneStepSession()
        checkClock()
    }

    /**
     * Ends the checkout. The last state stays on screen while the terminal animates back to
     * amount entry; from now on frames and late backend answers are ignored.
     */
    private fun close(event: PaymentEvent) {
        if (!active) {
            return
        }

        active = false
        attemptTimer.finish(
            if (event is PaymentEvent.ClassicPaymentRequested) {
                PaymentAttemptTimer.PAY_ANOTHER_WAY
            } else {
                PaymentAttemptTimer.CANCELLED
            },
        )
        abandonAttempt()
        timeoutJob?.cancel()
        faceGuide.reset()
        eventChannel.trySend(event)
    }

    override fun onCleared() {
        attemptTimer.finish(PaymentAttemptTimer.ABANDONED)
        voice.release()
        super.onCleared()
    }
}
