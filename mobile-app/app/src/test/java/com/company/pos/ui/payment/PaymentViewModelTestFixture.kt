package com.company.pos.ui.payment

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.data.network.ClockMonitor
import com.company.pos.data.network.StaticClockMonitor
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.data.repository.PaymentRepository
import com.company.pos.domain.Currency
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.PaymentId
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SmileSensitivity
import com.company.pos.domain.VoidOutcome
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.InMemoryPendingPaymentStore
import com.company.pos.testing.RecordingPayments
import com.company.pos.testing.RecordingRepository
import com.company.pos.testing.ScriptedFrameProcessor
import com.company.pos.testing.testCapture
import com.company.pos.ui.payment.PaymentUiState.Phase
import io.mockk.mockk
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.withContext

@OptIn(ExperimentalCoroutinesApi::class)
internal class PaymentViewModelTestFixture {
    val amount = Money(125_050, Currency.UYU)
    val timing = PaymentTiming(successHoldMs = 1_000, failureTimeoutMs = 5_000)
    private var ids = 0
    private var frameClockMs = 0L
    val processor = ScriptedFrameProcessor()
    val repository = RecordingRepository()
    val payments = RecordingPayments()
    val pendingStore = InMemoryPendingPaymentStore()
    val clock = FixedWallClock()
    val withoutSmile = SmileCheck(required = false)
    val withSmile = SmileCheck(required = true, sensitivity = SmileSensitivity.MEDIUM, holdMs = FIVE_FRAMES_MS)
    val approvedPhase = Phase.Success("Martina", "9a8b7c6d")
    val paymentId = requireNotNull(PaymentId.parseOrNull(RecordingPayments.PAYMENT_ID))
    val receipts = mutableListOf<Pair<Money, PaymentId>>()

    val viewModel: PaymentViewModel by lazy { createViewModel() }

    fun nextId(): String = "tx-${++ids}"

    fun createViewModel(
        identifications: IdentificationRepository = repository,
        paymentRepo: PaymentRepository = payments,
        monitor: ClockMonitor = StaticClockMonitor(),
        idGenerator: () -> String = ::nextId,
    ): PaymentViewModel =
        PaymentViewModel(
            processor = processor,
            identifications = identifications,
            payments = paymentRepo,
            pendingPayments = pendingStore,
            clock = clock,
            timing = timing,
            clockMonitor = monitor,
            monotonic = { frameClockMs },
            newTransactionId = idGenerator,
            receipts = { charged, id -> receipts += charged to id },
        )

    fun frame(): ImageProxy = mockk(relaxed = true)

    /** A face whose eyes are 60 pixels apart and whose mouth is [mouth] pixels wide. */
    fun mouth(mouth: Float): PipelineResult.FaceDetected =
        PipelineResult.FaceDetected(
            FaceBoundingBox(
                RectF(200f, 100f, 440f, 400f),
                0.9f,
                floatArrayOf(300f, 200f, 360f, 200f, 330f, 240f, 330f - mouth / 2, 280f, 330f + mouth / 2, 280f),
            ),
            640,
            480,
        )

    /** Enough neutral frames, 200 ms apart, for the detector to know the customer's neutral face. */
    fun neutralFrames(): Array<PipelineResult> = Array(6) { mouth(50f) }

    /** [count] frames of a clear smile after [neutralFrames]. */
    fun smileFrames(count: Int = 5): Array<PipelineResult> = Array(count) { mouth(62f) }

    fun face(
        left: Float = 200f,
        right: Float = 440f,
    ): PipelineResult.FaceDetected =
        PipelineResult.FaceDetected(FaceBoundingBox(RectF(left, 100f, right, 400f), 0.9f), 640, 480)

    fun completed(): PipelineResult.Completed = PipelineResult.Completed(testCapture())

    fun TestScope.feed(
        vararg results: PipelineResult,
        model: PaymentViewModel = viewModel,
    ) {
        for (result in results) {
            frameClockMs += FRAME_STEP_MS
            processor.enqueue(result)
            model.onFrame(frame())
            runCurrent()
        }
    }

    fun startCheckout(model: PaymentViewModel = viewModel) {
        model.begin(amount, mirrored = true, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
        processor.enqueue(completed())
        model.onFrame(frame())
    }

    /** An identification that answers only when the test says so; [uninterruptible] ignores cancellation. */
    class GatedIdentification(
        private val uninterruptible: Boolean,
    ) : IdentificationRepository {
        val answer = CompletableDeferred<IdentificationOutcome>()
        val requests = mutableListOf<String>()

        override suspend fun identify(
            capture: FaceCapture,
            requestId: String,
        ): IdentificationOutcome {
            requests += requestId

            return if (uninterruptible) withContext(NonCancellable) { answer.await() } else answer.await()
        }
    }

    class FailingPayments(
        private val failSale: Boolean = true,
    ) : PaymentRepository {
        override suspend fun pay(request: SaleRequest): SaleOutcome {
            check(!failSale) { "gateway exploded" }

            return RecordingPayments.approvedSale()
        }

        override suspend fun cancel(
            paymentId: PaymentId,
            requestId: String,
        ): VoidOutcome = error("gateway exploded")
    }

    class GatedPayments : PaymentRepository {
        val saleAnswer = CompletableDeferred<SaleOutcome>()
        val voidAnswer = CompletableDeferred<VoidOutcome>()
        var sales = 0
            private set
        var voids = 0
            private set

        override suspend fun pay(request: SaleRequest): SaleOutcome {
            sales++

            return saleAnswer.await()
        }

        override suspend fun cancel(
            paymentId: PaymentId,
            requestId: String,
        ): VoidOutcome {
            voids++

            return voidAnswer.await()
        }
    }

    private companion object {
        const val FRAME_STEP_MS = 200L
    }
}

/** Five smiling frames 200 ms apart span 800 ms: the smile hold the checkout tests use. */
internal const val FIVE_FRAMES_MS = 800L
