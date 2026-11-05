package com.company.pos.ui.payment

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import com.company.pos.ai.BiometricPipeline
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.liveness.LivenessResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.data.network.NetworkResult
import com.company.pos.data.repository.BiometricRepository
import com.company.pos.domain.AmountProvider
import com.company.pos.domain.Money
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PaymentViewModelTest {
    private val pipeline = mockk<BiometricPipeline>(relaxed = true)
    private val repository = mockk<BiometricRepository>()
    private val testDispatcher = StandardTestDispatcher()
    private val amounts =
        object : AmountProvider {
            override fun current() = Money(12_345)

            override fun next() = Money(54_321)
        }

    private lateinit var underTest: PaymentViewModel

    @Before
    fun setup() {
        Dispatchers.setMain(testDispatcher)
        underTest = PaymentViewModel(pipeline, repository, amounts)
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun `no face gives WaitingForFace and closes the frame`() =
        runTest {
            val image = mockk<ImageProxy>(relaxed = true)
            coEvery { pipeline.processFrame(any()) } returns PipelineResult.NoFaceDetected

            underTest.onFrame(image)
            testDispatcher.scheduler.runCurrent()

            assertEquals(PaymentUiState.Phase.WaitingForFace, underTest.state.value.phase)
            verify(exactly = 1) { image.close() }
        }

    @Test
    fun `detected face gives Aligning`() =
        runTest {
            val image = mockk<ImageProxy>(relaxed = true)
            val box = FaceBoundingBox(mockk<RectF>(relaxed = true), 0.9f)
            coEvery { pipeline.processFrame(any()) } returns PipelineResult.FaceDetected(box, 480, 640)

            underTest.onFrame(image)
            testDispatcher.scheduler.runCurrent()

            assertTrue(underTest.state.value.phase is PaymentUiState.Phase.Aligning)
            verify(exactly = 1) { image.close() }
        }

    @Test
    fun `frames are ignored while failure is shown`() =
        runTest {
            val first = mockk<ImageProxy>(relaxed = true)
            val second = mockk<ImageProxy>(relaxed = true)
            coEvery { pipeline.processFrame(any()) } returns
                PipelineResult.LivenessFailed(mockk<LivenessResult>(relaxed = true))

            underTest.onFrame(first)
            testDispatcher.scheduler.runCurrent()
            underTest.onFrame(second)
            testDispatcher.scheduler.runCurrent()

            assertTrue(underTest.state.value.phase is PaymentUiState.Phase.Failure)
            coVerify(exactly = 1) { pipeline.processFrame(any()) }
            verify(exactly = 1) { second.close() }
        }

    @Test
    fun `failure resets automatically after four seconds`() =
        runTest {
            val image = mockk<ImageProxy>(relaxed = true)
            coEvery { pipeline.processFrame(any()) } returns
                PipelineResult.LivenessFailed(mockk<LivenessResult>(relaxed = true))

            underTest.onFrame(image)
            testDispatcher.scheduler.runCurrent()
            assertTrue(underTest.state.value.phase is PaymentUiState.Phase.Failure)

            testDispatcher.scheduler.advanceTimeBy(4_001)
            testDispatcher.scheduler.runCurrent()

            assertEquals(PaymentUiState.Phase.WaitingForFace, underTest.state.value.phase)
            assertEquals(Money(54_321), underTest.state.value.amount)
        }

    @Test
    fun `timeout is shown as no connection and request carries the screen amount`() =
        runTest {
            val image = mockk<ImageProxy>(relaxed = true)
            coEvery { pipeline.processFrame(any()) } returns
                PipelineResult.Completed(
                    bestShot = mockk(relaxed = true),
                    liveness = mockk(relaxed = true),
                    embedding = floatArrayOf(0.1f),
                )
            coEvery { repository.verifyFace(any(), any<Long>(), any(), any(), any()) } returns NetworkResult.Timeout

            underTest.onFrame(image)
            testDispatcher.scheduler.runCurrent()

            assertEquals(
                PaymentUiState.Phase.Failure(FailureReason.NoConnection),
                underTest.state.value.phase,
            )
            coVerify { repository.verifyFace(any(), 12_345L, any(), any(), any()) }
        }
}
