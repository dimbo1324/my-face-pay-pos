package com.company.pos.testing

import androidx.camera.core.ImageProxy
import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.ai.PipelineResult
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.data.repository.PaymentRepository
import com.company.pos.data.settings.SettingsStore
import com.company.pos.domain.CustomerReference
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.LivenessHint
import com.company.pos.domain.PaymentId
import com.company.pos.domain.QualityScores
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.TerminalSettings
import com.company.pos.domain.VoidOutcome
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
    var released = false
        private set
    var failure: RuntimeException? = null

    fun enqueue(vararg results: PipelineResult) {
        queue.addAll(results)
    }

    override fun startNewTransaction() {
        transactions++
    }

    override suspend fun processFrame(imageProxy: ImageProxy): PipelineResult {
        failure?.let { throw it }
        last = queue.removeFirstOrNull() ?: last

        return last
    }

    override fun release() {
        released = true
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

fun testCapture(): FaceCapture =
    FaceCapture(ByteArray(FaceCapture.CROP_BYTES), QualityScores(0.9f, 120f, 0.4f), LivenessHint.UNAVAILABLE)
