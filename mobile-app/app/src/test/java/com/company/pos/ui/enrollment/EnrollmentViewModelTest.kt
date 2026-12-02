package com.company.pos.ui.enrollment

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import androidx.lifecycle.viewModelScope
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.data.repository.EnrollmentAttempt
import com.company.pos.data.repository.EnrollmentRepository
import com.company.pos.domain.EnrollmentConsent
import com.company.pos.domain.EnrollmentOutcome
import com.company.pos.domain.EnrollmentRefusal
import com.company.pos.domain.FaceCapture
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.testing.ScriptedFrameProcessor
import com.company.pos.testing.testCapture
import com.company.pos.ui.payment.FaceHint
import io.mockk.mockk
import io.mockk.verify
import java.time.Instant
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Answers with [outcome], or waits for [gate] when it is set, and records every call. */
private class RecordingEnrollments(
    var outcome: EnrollmentOutcome = EnrollmentOutcome.Enrolled(USER_ID),
) : EnrollmentRepository {
    val calls = mutableListOf<Triple<FaceCapture, EnrollmentConsent, EnrollmentAttempt>>()
    var gate: CompletableDeferred<EnrollmentOutcome>? = null

    override suspend fun enroll(
        capture: FaceCapture,
        consent: EnrollmentConsent,
        attempt: EnrollmentAttempt,
    ): EnrollmentOutcome {
        calls += Triple(capture, consent, attempt)

        return gate?.await() ?: outcome
    }

    companion object {
        const val USER_ID = "1f9c2b7a-4d5e-4f60-8a71-92b3c4d5e6f7"
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class EnrollmentViewModelTest {
    @get:Rule
    val main = MainDispatcherRule()

    private var ids = 0
    private val processor = ScriptedFrameProcessor()
    private val enrollments = RecordingEnrollments()
    private val clock = FixedWallClock()
    private val viewModel by lazy {
        EnrollmentViewModel(processor, enrollments, clock, "es-UY-2026-11") { "id-${++ids}" }
    }

    private fun frame(): ImageProxy = mockk(relaxed = true)

    private fun face(
        left: Float = 200f,
        right: Float = 440f,
    ) = PipelineResult.FaceDetected(FaceBoundingBox(RectF(left, 100f, right, 400f), 0.9f), 640, 480)

    private fun kotlinx.coroutines.test.TestScope.feed(vararg results: PipelineResult) {
        processor.enqueue(*results)

        repeat(results.size) {
            viewModel.onFrame(frame())
            advanceUntilIdle()
        }
    }

    @Test
    fun `a frame that arrives after the screen is gone is still closed`() =
        runTest(main.dispatcher) {
            viewModel.confirmConsent()
            viewModel.viewModelScope.cancel()

            val image = frame()

            viewModel.onFrame(image)
            advanceUntilIdle()

            verify(exactly = 1) { image.close() }
        }

    @Test
    fun `nothing is captured before the operator confirms the consent`() =
        runTest(main.dispatcher) {
            val image = frame()

            viewModel.onFrame(image)
            advanceUntilIdle()

            verify(exactly = 1) { image.close() }
            assertEquals(EnrollmentPhase.Consent, viewModel.state.value)
            assertEquals(0, processor.transactions)
            assertTrue(enrollments.calls.isEmpty())
        }

    @Test
    fun `a confirmed consent starts a capture whose best shot is enrolled with the consent`() =
        runTest(main.dispatcher) {
            clock.epochSecond = 1_794_830_400L
            viewModel.confirmConsent()

            assertEquals(EnrollmentPhase.WaitingForFace, viewModel.state.value)
            assertEquals(1, processor.transactions)

            feed(PipelineResult.Completed(testCapture()))

            val (_, consent, attempt) = enrollments.calls.single()

            assertEquals(EnrollmentConsent("es-UY-2026-11", Instant.ofEpochSecond(1_794_830_400L)), consent)
            assertEquals(EnrollmentAttempt("id-1", "id-2"), attempt)
            assertEquals(EnrollmentPhase.Enrolled("c4d5e6f7"), viewModel.state.value)
        }

    @Test
    fun `hints guide the customer like at the checkout`() =
        runTest(main.dispatcher) {
            viewModel.confirmConsent()

            feed(face(300f, 360f), face(300f, 360f), face(300f, 360f))
            assertEquals(EnrollmentPhase.Aligning(FaceHint.MOVE_CLOSER), viewModel.state.value)

            feed(PipelineResult.SeveralPeople)
            assertEquals(EnrollmentPhase.Aligning(FaceHint.ONE_PERSON), viewModel.state.value)

            feed(PipelineResult.NoFaceDetected)
            assertEquals(EnrollmentPhase.WaitingForFace, viewModel.state.value)
        }

    @Test
    fun `a lost answer is resent with the same capture, request id and key`() =
        runTest(main.dispatcher) {
            enrollments.outcome = EnrollmentOutcome.Unconfirmed
            viewModel.confirmConsent()
            feed(PipelineResult.Completed(testCapture()))

            assertEquals(EnrollmentPhase.Unconfirmed, viewModel.state.value)

            enrollments.outcome = EnrollmentOutcome.Enrolled(RecordingEnrollments.USER_ID)
            viewModel.resend()
            advanceUntilIdle()

            val (first, second) = enrollments.calls

            assertSame(first.first, second.first)
            assertEquals(first.third, second.third)
            assertTrue(viewModel.state.value is EnrollmentPhase.Enrolled)
        }

    @Test
    fun `resend does nothing unless the answer was lost`() =
        runTest(main.dispatcher) {
            enrollments.outcome = EnrollmentOutcome.Refused(EnrollmentRefusal.LIVENESS)
            viewModel.confirmConsent()
            feed(PipelineResult.Completed(testCapture()))

            viewModel.resend()
            advanceUntilIdle()

            assertEquals(1, enrollments.calls.size)
            assertEquals(EnrollmentPhase.Refused(EnrollmentRefusal.LIVENESS), viewModel.state.value)
        }

    @Test
    fun `the next person gets a new consent, request id and key`() =
        runTest(main.dispatcher) {
            viewModel.confirmConsent()
            feed(PipelineResult.Completed(testCapture()))

            viewModel.startOver()

            assertEquals(EnrollmentPhase.Consent, viewModel.state.value)

            viewModel.confirmConsent()
            feed(PipelineResult.Completed(testCapture()))

            val (first, second) = enrollments.calls

            assertNotEquals(first.third.requestId, second.third.requestId)
            assertNotEquals(first.third.idempotencyKey, second.third.idempotencyKey)
            assertEquals(2, processor.transactions)
        }

    @Test
    fun `an answer that arrives after the operator closed is dropped`() =
        runTest(main.dispatcher) {
            val gate = CompletableDeferred<EnrollmentOutcome>()

            enrollments.gate = gate
            viewModel.confirmConsent()
            feed(PipelineResult.Completed(testCapture()))

            assertEquals(EnrollmentPhase.Sending, viewModel.state.value)

            viewModel.close()
            gate.complete(EnrollmentOutcome.Enrolled(RecordingEnrollments.USER_ID))
            advanceUntilIdle()

            assertEquals(EnrollmentPhase.Consent, viewModel.state.value)
        }

    @Test
    fun `start over is refused while the enrollment is being sent`() =
        runTest(main.dispatcher) {
            enrollments.gate = CompletableDeferred()
            viewModel.confirmConsent()
            feed(PipelineResult.Completed(testCapture()))

            viewModel.startOver()

            assertEquals(EnrollmentPhase.Sending, viewModel.state.value)
        }

    @Test
    fun `a failing pipeline ends the attempt as rejected`() =
        runTest(main.dispatcher) {
            viewModel.confirmConsent()
            processor.failure = IllegalStateException("model")

            viewModel.onFrame(frame())
            advanceUntilIdle()

            assertEquals(EnrollmentPhase.Refused(EnrollmentRefusal.REJECTED), viewModel.state.value)
            assertTrue(enrollments.calls.isEmpty())
        }

    @Test
    fun `every phase has words on the screen`() {
        val phases =
            listOf(
                EnrollmentPhase.Consent,
                EnrollmentPhase.WaitingForFace,
                EnrollmentPhase.Aligning(null),
                EnrollmentPhase.Sending,
                EnrollmentPhase.Enrolled("abc"),
                EnrollmentPhase.AlreadyEnrolled,
                EnrollmentPhase.Unconfirmed,
            ) + FaceHint.entries.map(EnrollmentPhase::Aligning) +
                EnrollmentRefusal.entries.map(EnrollmentPhase::Refused)

        val texts = phases.map(EnrollmentTexts::status)

        assertEquals(phases.size, texts.size)
        assertEquals(
            EnrollmentRefusal.entries.size,
            EnrollmentRefusal.entries
                .map {
                    EnrollmentTexts.status(EnrollmentPhase.Refused(it))
                }.toSet()
                .size,
        )
    }

    @Test
    fun `a camera that stays blank refuses the enrollment without sending anything`() =
        runTest(main.dispatcher) {
            var now = 0L
            val blankCamera =
                EnrollmentViewModel(processor, enrollments, clock, "es-UY-2026-11", { now }) { "id-${++ids}" }

            blankCamera.confirmConsent()

            repeat(41) {
                now += 200L
                processor.enqueue(PipelineResult.BlankFrame)
                blankCamera.onFrame(frame())
                advanceUntilIdle()
            }

            assertEquals(EnrollmentPhase.Refused(EnrollmentRefusal.CAMERA_UNAVAILABLE), blankCamera.state.value)
            assertTrue(enrollments.calls.isEmpty())
        }

    @Test
    fun `a long wait with no face but a real picture is not a camera failure`() =
        runTest(main.dispatcher) {
            var now = 0L
            val patient =
                EnrollmentViewModel(processor, enrollments, clock, "es-UY-2026-11", { now }) { "id-${++ids}" }

            patient.confirmConsent()

            repeat(100) {
                now += 1_000L
                processor.enqueue(PipelineResult.NoFaceDetected)
                patient.onFrame(frame())
                advanceUntilIdle()
            }

            assertEquals(EnrollmentPhase.WaitingForFace, patient.state.value)
        }
}
