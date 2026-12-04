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
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SmileSensitivity
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.InMemoryPendingPaymentStore
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingPayments
import com.company.pos.testing.RecordingRepository
import com.company.pos.testing.RecordingVoicePrompter
import com.company.pos.testing.ScriptedFrameProcessor
import com.company.pos.testing.testCapture
import com.company.pos.ui.feedback.VoicePrompt
import com.company.pos.ui.payment.PaymentUiState.Phase
import io.mockk.mockk
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The spoken "smile to pay" prompt of the checkout. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PaymentVoicePromptTest {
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
    private val voice = RecordingVoicePrompter()
    private var ids = 0
    private var frameClockMs = 0L

    private fun model(): PaymentViewModel =
        PaymentViewModel(
            processor,
            repository,
            payments,
            pendingStore,
            FixedWallClock(),
            timing,
            voice = voice,
            monotonic = { frameClockMs },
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
            frameClockMs += 200L
            processor.enqueue(result)
            viewModel.onFrame(frame())
            runCurrent()
        }
    }

    private fun TestScope.wait(ms: Long) {
        advanceTimeBy(ms)
        runCurrent()
    }

    @Test
    fun `the smile prompt is spoken once in the app language and stops when the smile confirms`() =
        runTest(main.dispatcher) {
            val viewModel = model()

            viewModel.setVoicePrompt(enabled = true, language = AppLanguage.RUSSIAN)
            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            feed(viewModel, PipelineResult.Completed(testCapture()))

            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
            assertEquals(listOf(VoicePrompt.SMILE_TO_PAY to AppLanguage.RUSSIAN), voice.spoken)
            assertEquals(0, voice.stops)

            feed(viewModel, *neutralThenSmile)

            assertTrue(viewModel.state.value.phase is Phase.Success)
            assertEquals(1, voice.spoken.size)
            assertEquals(1, voice.stops)
        }

    @Test
    fun `the prompt stops when the smile times out, the face is lost or the checkout is cancelled`() =
        runTest(main.dispatcher) {
            val viewModel = model()

            viewModel.setVoicePrompt(enabled = true, language = AppLanguage.SPANISH_UY)
            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            feed(viewModel, PipelineResult.Completed(testCapture()))
            wait(PaymentTiming().smileTimeoutMs + 1)

            assertEquals(Phase.Failure(FailureReason.SMILE_MISSING), viewModel.state.value.phase)
            assertEquals(1, voice.stops)

            viewModel.retry()
            feed(viewModel, PipelineResult.Completed(testCapture()), PipelineResult.NoFaceDetected)

            assertEquals(2, voice.spoken.size)
            assertEquals(2, voice.stops)

            feed(viewModel, PipelineResult.SeveralPeople)

            assertEquals(2, voice.stops)

            viewModel.retry()
            feed(viewModel, PipelineResult.Completed(testCapture()))
            viewModel.cancel()

            assertEquals(3, voice.spoken.size)
            assertEquals(3, voice.stops)
            assertEquals(emptyList<SaleRequest>(), payments.sales)
        }

    @Test
    fun `with the voice prompt off nothing is said`() =
        runTest(main.dispatcher) {
            val viewModel = model()

            viewModel.setVoicePrompt(enabled = false, language = AppLanguage.ENGLISH)
            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            feed(viewModel, PipelineResult.Completed(testCapture()), *neutralThenSmile)

            assertTrue(viewModel.state.value.phase is Phase.Success)
            assertEquals(emptyList<Pair<VoicePrompt, AppLanguage>>(), voice.spoken)
            assertEquals(0, voice.stops)
        }

    @Test
    fun `a terminal without a voice still waits for the smile and charges after it`() =
        runTest(main.dispatcher) {
            voice.available = false

            val viewModel = model()

            viewModel.setVoicePrompt(enabled = true, language = AppLanguage.ENGLISH)
            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            feed(viewModel, PipelineResult.Completed(testCapture()))

            assertEquals(Phase.ConfirmSmile, viewModel.state.value.phase)
            assertEquals(1, voice.spoken.size)
            assertEquals(emptyList<SaleRequest>(), payments.sales)

            feed(viewModel, *neutralThenSmile)

            assertTrue(viewModel.state.value.phase is Phase.Success)
            assertEquals(0, voice.stops)
        }

    @Test
    fun `the voice is released with the checkout`() =
        runTest(main.dispatcher) {
            val store = ViewModelStore()
            val viewModel =
                ViewModelProvider.create(store, viewModelFactory { initializer { model() } })[PaymentViewModel::class]

            viewModel.begin(amount, mirrored = false, smile = withSmile, flow = PaymentFlow.TWO_STEP)
            store.clear()

            assertTrue(voice.released)
        }
}
