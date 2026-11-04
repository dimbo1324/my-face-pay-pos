package com.company.pos.ui.main

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import com.company.pos.ai.BiometricPipeline
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.data.repository.BiometricRepository
import io.mockk.coEvery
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
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class MainPosViewModelTest {

    private val pipeline = mockk<BiometricPipeline>(relaxed = true)
    private val repository = mockk<BiometricRepository>(relaxed = true)
    private val testDispatcher = StandardTestDispatcher()

    private lateinit var underTest: MainPosViewModel

    @Before
    fun setup() {
        Dispatchers.setMain(testDispatcher)
        underTest = MainPosViewModel(pipeline, repository)
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun `processCameraFrame with NoFaceDetected updates status to LOOKING_FOR_FACE`() = runTest {
        val imageProxy = mockk<ImageProxy>(relaxed = true)
        coEvery { pipeline.processFrame(any()) } returns PipelineResult.NoFaceDetected

        underTest.processCameraFrame(imageProxy)
        testDispatcher.scheduler.advanceUntilIdle()

        val state = underTest.uiState.value
        assertEquals(BiometricStatus.LOOKING_FOR_FACE, state.status)
        // Verify image proxy is closed in the finally block
        verify(exactly = 1) { imageProxy.close() }
    }

    @Test
    fun `processCameraFrame with FaceDetected updates status to FACE_DETECTED`() = runTest {
        val imageProxy = mockk<ImageProxy>(relaxed = true)
        val rect = mockk<RectF>(relaxed = true)
        val faceBox = FaceBoundingBox(rect, 0.9f)

        coEvery { pipeline.processFrame(any()) } returns PipelineResult.FaceDetected(faceBox)

        underTest.processCameraFrame(imageProxy)
        testDispatcher.scheduler.advanceUntilIdle()

        val state = underTest.uiState.value
        assertEquals(BiometricStatus.FACE_DETECTED, state.status)
        assertEquals(rect, state.faceBoundingBox)
        verify(exactly = 1) { imageProxy.close() }
    }
}
