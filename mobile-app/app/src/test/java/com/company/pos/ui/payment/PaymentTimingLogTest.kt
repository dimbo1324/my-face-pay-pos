package com.company.pos.ui.payment

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.data.repository.PaymentRepository
import com.company.pos.domain.Currency
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.PaymentId
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SmileSensitivity
import com.company.pos.domain.VoidOutcome
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.InMemoryPendingPaymentStore
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingPayments
import com.company.pos.testing.RecordingRepository
import com.company.pos.testing.RecordingTree
import com.company.pos.testing.ScriptedFrameProcessor
import com.company.pos.testing.testCapture
import com.company.pos.ui.payment.PaymentUiState.Phase
import io.mockk.mockk
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import timber.log.Timber

/** The `PaymentTiming` line and the step lines of every checkout attempt. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PaymentTimingLogTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val amount = Money(125_050, Currency.UYU)
    private val timing = PaymentTiming(successHoldMs = 1_000, failureTimeoutMs = 5_000)
    private val withSmile = SmileCheck(required = true, sensitivity = SmileSensitivity.MEDIUM, holdMs = FIVE_FRAMES_MS)
    private val withoutSmile = SmileCheck(required = false)
    private val processor = ScriptedFrameProcessor()
    private val repository = RecordingRepository()
    private val payments = RecordingPayments()
    private val pendingStore = InMemoryPendingPaymentStore()
    private val tree = RecordingTree()
    private var ids = 0
    private var identifyMs = 0L
    private var payMs = 0L

    private val slowIdentifications =
        object : IdentificationRepository {
            override suspend fun identify(
                capture: FaceCapture,
                requestId: String,
            ): IdentificationOutcome {
                delay(identifyMs)

                return repository.identify(capture, requestId)
            }
        }

    private val slowPayments =
        object : PaymentRepository {
            override suspend fun pay(request: SaleRequest): SaleOutcome {
                delay(payMs)

                return payments.pay(request)
            }

            override suspend fun cancel(
                paymentId: PaymentId,
                requestId: String,
            ): VoidOutcome = payments.cancel(paymentId, requestId)
        }

    private fun TestScope.model(): PaymentViewModel =
        PaymentViewModel(
            processor,
            slowIdentifications,
            slowPayments,
            pendingStore,
            FixedWallClock(),
            timing,
            monotonic = { testScheduler.currentTime },
        ) { "tx-${++ids}" }

    private fun frame(): ImageProxy = mockk(relaxed = true)

    /** A face whose eyes are 60 pixels apart and whose mouth is [mouth] pixels wide. */
    private fun mouth(mouth: Float) =
        PipelineResult.FaceDetected(
            FaceBoundingBox(
                RectF(200f, 100f, 440f, 400f),
                0.9f,
                floatArrayOf(300f, 200f, 360f, 200f, 330f, 240f, 330f - mouth / 2, 280f, 330f + mouth / 2, 280f),
            ),
            640,
            480,
        )

    private val neutralThenSmile = Array(6) { mouth(50f) } + Array(5) { mouth(62f) }

    private fun TestScope.feed(
        viewModel: PaymentViewModel,
        vararg results: PipelineResult,
    ) {
        for (result in results) {
            processor.enqueue(result)
            viewModel.onFrame(frame())
            runCurrent()
        }
    }

    private fun TestScope.wait(ms: Long) {
        advanceTimeBy(ms)
        runCurrent()
    }

    private fun timingLines() = tree.messages(PaymentAttemptTimer.TAG)

    @Before
    fun plantTree() {
        Timber.plant(tree)
    }

    @After
    fun uprootTree() {
        Timber.uproot(tree)
    }

    @Test
    fun `an attempt still running when the screen goes away is logged as abandoned`() =
        runTest(main.dispatcher) {
            val store = ViewModelStore()
            val viewModel =
                ViewModelProvider.create(store, viewModelFactory { initializer { model() } })[PaymentViewModel::class]

            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            store.clear()

            assertEquals(
                listOf(
                    "payment timing: sale=tx-2 outcome=ABANDONED smile_to_answer_ms=-1 frame_to_answer_ms=-1 " +
                        "identify_ms=-1 pay_ms=-1",
                ),
                timingLines(),
            )
        }

    @Test
    fun `an approved payment after a smile logs one timing line with every duration`() =
        runTest(main.dispatcher) {
            identifyMs = 300
            payMs = 500

            val viewModel = model()

            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            feed(viewModel, PipelineResult.Completed(testCapture()))
            wait(identifyMs)

            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)

            wait(1_000)
            neutralThenSmile.forEach {
                wait(200)
                feed(viewModel, it)
            }
            wait(payMs)

            assertTrue(viewModel.state.value.phase is Phase.Success)

            advanceUntilIdle()

            assertEquals(
                listOf(
                    "payment timing: sale=tx-2 outcome=APPROVED smile_to_answer_ms=500 frame_to_answer_ms=4000 " +
                        "identify_ms=300 pay_ms=500",
                ),
                timingLines(),
            )

            val steps =
                tree
                    .messages()
                    .filter {
                        it.startsWith(
                            "payment step: sale=tx-2 ",
                        )
                    }.map { it.substringAfter("step=") }

            assertEquals(
                listOf(
                    "best_shot_sent since_start_ms=0",
                    "identified since_start_ms=300",
                    "smile_confirmed since_start_ms=3500",
                    "payment_sent since_start_ms=3500",
                    "answer_received since_start_ms=4000",
                ),
                steps,
            )
        }

    @Test
    fun `a payment without the smile and a void after it still log one line`() =
        runTest(main.dispatcher) {
            identifyMs = 200
            payMs = 400

            val viewModel = model()

            viewModel.begin(amount, mirrored = false, smile = withoutSmile, flow = PaymentFlow.TWO_STEP)
            feed(viewModel, PipelineResult.Completed(testCapture()))
            wait(identifyMs + payMs)
            viewModel.voidPayment()
            runCurrent()

            assertTrue(viewModel.state.value.phase is Phase.Voided)

            advanceUntilIdle()

            assertEquals(
                listOf(
                    "payment timing: sale=tx-2 outcome=APPROVED smile_to_answer_ms=-1 frame_to_answer_ms=600 " +
                        "identify_ms=200 pay_ms=400",
                ),
                timingLines(),
            )
        }

    @Test
    fun `a missing smile and a stranger log their failure without a payment time`() =
        runTest(main.dispatcher) {
            identifyMs = 250

            val viewModel = model()

            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            feed(viewModel, PipelineResult.Completed(testCapture()))
            wait(identifyMs)
            wait(PaymentTiming().smileTimeoutMs)

            repository.outcome = IdentificationOutcome.NotFound
            viewModel.retry()
            feed(viewModel, PipelineResult.Completed(testCapture()))
            wait(identifyMs)

            assertEquals(
                listOf(
                    "payment timing: sale=tx-2 outcome=SMILE_MISSING smile_to_answer_ms=-1 frame_to_answer_ms=10250 " +
                        "identify_ms=250 pay_ms=-1",
                    "payment timing: sale=tx-3 outcome=NOT_FOUND smile_to_answer_ms=-1 frame_to_answer_ms=250 " +
                        "identify_ms=250 pay_ms=-1",
                ),
                timingLines(),
            )
        }

    @Test
    fun `leaving before a result logs the way the attempt ended`() =
        runTest(main.dispatcher) {
            val viewModel = model()

            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            viewModel.cancel()
            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            viewModel.payAnotherWay()

            assertEquals(
                listOf(
                    "payment timing: sale=tx-2 outcome=CANCELLED smile_to_answer_ms=-1 frame_to_answer_ms=-1 " +
                        "identify_ms=-1 pay_ms=-1",
                    "payment timing: sale=tx-3 outcome=PAY_ANOTHER_WAY smile_to_answer_ms=-1 frame_to_answer_ms=-1 " +
                        "identify_ms=-1 pay_ms=-1",
                ),
                timingLines(),
            )
        }

    @Test
    fun `a resumed sale logs only its payment time`() =
        runTest(main.dispatcher) {
            payMs = 700
            payments.sale = SaleOutcome.Declined(com.company.pos.domain.DeclineReason.INSUFFICIENT_FUNDS)

            val viewModel = model()
            val earlier =
                PendingPayment(
                    SaleRequest("sale-earlier", "identification-earlier", amount),
                    FixedWallClock.START_EPOCH_SECOND - 60L,
                )

            viewModel.resume(earlier, mirrored = false)
            wait(payMs)

            assertEquals(
                listOf(
                    "payment timing: sale=identification-earlier outcome=PAYMENT_INSUFFICIENT_FUNDS " +
                        "smile_to_answer_ms=-1 frame_to_answer_ms=-1 identify_ms=-1 pay_ms=700",
                ),
                timingLines(),
            )
        }

    @Test
    fun `the timer ignores marks outside an attempt and abandons an attempt that is restarted`() {
        var now = 1_000L
        val timer = PaymentAttemptTimer { now }

        timer.bestShotSent()
        timer.finish("APPROVED")

        assertFalse(timer.running)

        timer.start("a")
        now += 40
        timer.bestShotSent()
        timer.start("b")
        now += 10
        timer.finish(PaymentAttemptTimer.outcomeOf(Phase.Voided("REF")) ?: "none")

        assertEquals(null, PaymentAttemptTimer.outcomeOf(Phase.Paying))
        assertEquals(
            listOf(
                "payment timing: sale=a outcome=ABANDONED smile_to_answer_ms=-1 frame_to_answer_ms=0 " +
                    "identify_ms=-1 pay_ms=-1",
                "payment timing: sale=b outcome=VOIDED smile_to_answer_ms=-1 frame_to_answer_ms=-1 " +
                    "identify_ms=-1 pay_ms=-1",
            ),
            timingLines(),
        )
    }
}
