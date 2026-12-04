package com.company.pos.testing

import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.ai.PipelineResult
import com.company.pos.data.network.WallClock
import com.company.pos.data.pending.PendingPaymentStore
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.data.repository.PaymentRepository
import com.company.pos.data.settings.SettingsStore
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CustomerReference
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.LivenessHint
import com.company.pos.domain.PaymentId
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.QualityScores
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.TerminalSettings
import com.company.pos.domain.VoidOutcome
import com.company.pos.ui.feedback.VoicePrompt
import com.company.pos.ui.feedback.VoicePrompter
import com.company.pos.utils.CloseOnceImageProxy
import java.time.Instant
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.junit.rules.TestWatcher
import org.junit.runner.Description
import timber.log.Timber

/** Routes `Dispatchers.Main` (and so `viewModelScope`) to a controllable test dispatcher. */
@OptIn(ExperimentalCoroutinesApi::class)
class MainDispatcherRule(
    val dispatcher: TestDispatcher = StandardTestDispatcher(),
) : TestWatcher() {
    override fun starting(description: Description) {
        Dispatchers.setMain(dispatcher)
    }

    override fun finished(description: Description) {
        Dispatchers.resetMain()
    }
}

class InMemorySettingsStore(
    initial: TerminalSettings = TerminalSettings(),
) : SettingsStore {
    private val state = MutableStateFlow(initial)

    override val settings: StateFlow<TerminalSettings> = state

    override fun update(transform: (TerminalSettings) -> TerminalSettings) {
        state.update(transform)
    }
}

/** Returns queued pipeline results in order; repeats the last one when the queue runs dry. */
class ScriptedFrameProcessor(
    vararg results: PipelineResult,
) : FaceFrameProcessor {
    private val queue = ArrayDeque(results.toList())
    private var last: PipelineResult = PipelineResult.NoFaceDetected
    var transactions = 0
        private set
    var failure: RuntimeException? = null

    fun enqueue(vararg results: PipelineResult) {
        queue.addAll(results)
    }

    override fun startNewTransaction() {
        transactions++
    }

    override suspend fun processFrame(imageProxy: CloseOnceImageProxy): PipelineResult {
        failure?.let { throw it }
        last = queue.removeFirstOrNull() ?: last

        return last
    }

    /** Frames read for the smile confirmation, without a best shot. */
    var tracked = 0
        private set

    override suspend fun trackFace(imageProxy: CloseOnceImageProxy): PipelineResult {
        tracked++

        return processFrame(imageProxy)
    }
}

/** Answers every identification with [outcome] and records the request ids it was asked for. */
class RecordingRepository(
    var outcome: IdentificationOutcome = approved(),
) : IdentificationRepository {
    val requests = mutableListOf<String>()

    override suspend fun identify(
        capture: FaceCapture,
        requestId: String,
    ): IdentificationOutcome {
        requests += requestId

        return outcome
    }

    companion object {
        const val USER_ID = "1f9c2b7a-4d5e-4f60-8a71-92b3c4d5e6f7"

        fun approved(name: String? = "Martina"): IdentificationOutcome =
            IdentificationOutcome.Matched(CustomerReference(USER_ID, name))
    }
}

/** Answers every sale and void with a fixed outcome and records what it was asked for. */
class RecordingPayments(
    var sale: SaleOutcome = approvedSale(),
    var voidOutcome: VoidOutcome = VoidOutcome.Voided,
) : PaymentRepository {
    val sales = mutableListOf<SaleRequest>()
    val voids = mutableListOf<Pair<PaymentId, String>>()

    override suspend fun pay(request: SaleRequest): SaleOutcome {
        sales += request

        return sale
    }

    override suspend fun cancel(
        paymentId: PaymentId,
        requestId: String,
    ): VoidOutcome {
        voids += paymentId to requestId

        return voidOutcome
    }

    companion object {
        const val PAYMENT_ID = "9a8b7c6d-1e2f-4a3b-8c4d-5e6f7a8b9c0d"

        fun approvedSale(): SaleOutcome = SaleOutcome.Approved(requireNotNull(PaymentId.parseOrNull(PAYMENT_ID)))
    }
}

fun testCapture(context: com.company.pos.domain.ContextView? = null): FaceCapture =
    FaceCapture(ByteArray(FaceCapture.CROP_BYTES), QualityScores(0.9f, 120f, 0.4f), LivenessHint.UNAVAILABLE, context)

/** A stand-in wide view: three bytes that pose as a JPEG of 320x240 pixels. */
fun testContext(): com.company.pos.domain.ContextView =
    com.company.pos.domain
        .ContextView(byteArrayOf(1, 2, 3), 320, 240)

/** A clock that stands still at [epochSecond] until a test moves it. */
class FixedWallClock(
    var epochSecond: Long = START_EPOCH_SECOND,
) : WallClock {
    override fun now(): Instant = Instant.ofEpochSecond(epochSecond)

    companion object {
        const val START_EPOCH_SECOND = 1_800_000_000L
    }
}

/** Keeps the unresolved attempt in memory; [saveSucceeds] and [clearSucceeds] simulate a failing disk. */
class InMemoryPendingPaymentStore(
    initial: PendingPayment? = null,
) : PendingPaymentStore {
    private val state = MutableStateFlow(initial)

    var saveSucceeds = true
    var clearSucceeds = true
    val saved = mutableListOf<PendingPayment>()
    val cleared = mutableListOf<String>()

    override val pending: StateFlow<PendingPayment?> = state

    override suspend fun save(payment: PendingPayment): Boolean {
        val existing = state.value

        if (!saveSucceeds || (existing != null && existing.request.requestId != payment.request.requestId)) {
            return false
        }

        saved += payment
        state.value = payment

        return true
    }

    override suspend fun clear(requestId: String): Boolean {
        if (!clearSucceeds) {
            return false
        }

        cleared += requestId

        if (state.value?.request?.requestId == requestId) {
            state.value = null
        }

        return true
    }
}

/** Records what the checkout asked to say; [available] false plays a terminal without a voice. */
class RecordingVoicePrompter(
    var available: Boolean = true,
) : VoicePrompter {
    val spoken = mutableListOf<Pair<VoicePrompt, AppLanguage>>()
    var stops = 0
        private set
    var released = false
        private set

    override fun speak(
        prompt: VoicePrompt,
        language: AppLanguage,
    ): Boolean {
        spoken += prompt to language

        return available
    }

    override fun stop() {
        stops++
    }

    override fun release() {
        released = true
    }
}

/** Keeps every Timber line as `(tag, message)`, for assertions on what was logged. */
class RecordingTree : Timber.Tree() {
    private val lines = mutableListOf<Pair<String?, String>>()

    override fun log(
        priority: Int,
        tag: String?,
        message: String,
        t: Throwable?,
    ) {
        synchronized(lines) { lines += tag to message }
    }

    fun messages(tag: String? = null): List<String> =
        synchronized(lines) { lines.filter { tag == null || it.first == tag }.map { it.second } }
}
