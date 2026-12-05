package com.company.pos.ui.practice

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.RefusalReason
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SmileSensitivity
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.RecordingRepository
import com.company.pos.testing.ScriptedFrameProcessor
import com.company.pos.testing.testCapture
import com.company.pos.ui.payment.FaceHint
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PracticeViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val processor = ScriptedFrameProcessor()
    private val identifications = RecordingRepository()
    private var nowMs = 0L
    private var requestNumber = 0
    private val model =
        PracticeViewModel(
            processor,
            identifications,
            monotonic = { nowMs },
            newRequestId = { "practice-${++requestNumber}" },
        )
    private val smile = SmileCheck(required = true, sensitivity = SmileSensitivity.MEDIUM, holdMs = 800)

    private fun mouth(width: Float): PipelineResult.FaceDetected =
        PipelineResult.FaceDetected(
            FaceBoundingBox(
                RectF(200f, 100f, 440f, 400f),
                0.9f,
                floatArrayOf(300f, 200f, 360f, 200f, 330f, 240f, 330f - width / 2, 280f, 330f + width / 2, 280f),
            ),
            640,
            480,
        )

    private fun TestScope.feed(
        vararg results: PipelineResult,
        stepMs: Long = 200L,
    ) {
        for (result in results) {
            nowMs += stepMs
            processor.enqueue(result)
            model.onFrame(mockk(relaxed = true))
            runCurrent()
        }
    }

    private fun TestScope.smileUntilConfirmed() {
        feed(*Array(6) { mouth(50f) })
        feed(*Array(8) { mouth(62f) })
    }

    @Test
    fun `a smile is confirmed on screen and nothing is identified while the server check is off`() =
        runTest(main.dispatcher) {
            model.setServerCheck(false)
            model.start(mirrored = false, smile = smile)

            smileUntilConfirmed()

            val state = model.state.value

            assertEquals(PracticeFace.ONE, state.who)
            assertEquals(PracticeSmile.CONFIRMED, state.smileStatus)
            assertEquals(SmileMeter.CONFIRMED, state.smile)
            assertEquals(PracticeCheck.Off, state.check)
            assertNotNull(state.face)
            assertTrue(identifications.requests.isEmpty())
        }

    @Test
    fun `a confirmed smile is shown for a while and then measured again`() =
        runTest(main.dispatcher) {
            model.setServerCheck(false)
            model.start(mirrored = false, smile = smile)
            smileUntilConfirmed()

            feed(mouth(50f), stepMs = PracticeViewModel.CONFIRMED_SHOW_MS + 1)

            assertEquals(PracticeSmile.CALIBRATING, model.state.value.smileStatus)
        }

    @Test
    fun `a lost face or a second person is said in words and the smile starts over`() =
        runTest(main.dispatcher) {
            model.setServerCheck(false)
            model.start(mirrored = false, smile = smile)
            feed(mouth(50f))

            feed(PipelineResult.NoFaceDetected)

            assertEquals(PracticeFace.NONE, model.state.value.who)
            assertNull(model.state.value.face)

            feed(PipelineResult.SeveralPeople)

            assertEquals(PracticeFace.SEVERAL, model.state.value.who)
            assertEquals(FaceHint.ONE_PERSON, model.state.value.hint)
            assertEquals(PracticeSmile.CALIBRATING, model.state.value.smileStatus)
        }

    @Test
    fun `a best shot is identified only, its answer stays on screen and the next waits`() =
        runTest(main.dispatcher) {
            model.start(mirrored = false, smile = smile)
            val transactions = processor.transactions

            feed(PipelineResult.Completed(testCapture()))

            assertEquals(listOf("practice-1"), identifications.requests)
            assertEquals(
                PracticeCheck.Matched(RecordingRepository.USER_ID.takeLast(8)),
                model.state.value.check,
            )
            assertEquals(transactions + 1, processor.transactions)

            feed(PipelineResult.Completed(testCapture()))

            assertEquals(1, identifications.requests.size)

            feed(PipelineResult.Completed(testCapture()), stepMs = PracticeViewModel.CHECK_INTERVAL_MS)

            assertEquals(2, identifications.requests.size)
        }

    @Test
    fun `a refusal is a line of text, not a result screen`() =
        runTest(main.dispatcher) {
            identifications.outcome = IdentificationOutcome.Refused(RefusalReason.LIVENESS)
            model.start(mirrored = false, smile = smile)

            feed(PipelineResult.Completed(testCapture()))

            assertEquals(PracticeCheck.Refused(RefusalReason.LIVENESS), model.state.value.check)
        }

    @Test
    fun `a stopped practice closes frames without reading them`() =
        runTest(main.dispatcher) {
            model.start(mirrored = false, smile = smile)
            model.stop()
            val frame = mockk<ImageProxy>(relaxed = true)

            processor.enqueue(mouth(50f))
            model.onFrame(frame)
            runCurrent()

            verify(exactly = 1) { frame.close() }
            assertEquals(PracticeFace.NONE, model.state.value.who)
        }

    @Test
    fun `the frame rate is counted over the last two seconds`() {
        val meter = FrameRateMeter()

        assertNull(meter.perSecond(0L))

        for (time in 0L..2_000L step 250L) meter.tick(time)

        assertEquals(4f, meter.perSecond(2_000L)!!, 0.01f)

        meter.tick(4_000L)

        assertEquals(0.5f, meter.perSecond(4_000L)!!, 0.01f)

        meter.reset()

        assertNull(meter.perSecond(4_000L))
    }
}
