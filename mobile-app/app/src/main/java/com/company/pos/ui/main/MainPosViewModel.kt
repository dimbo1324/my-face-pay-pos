package com.company.pos.ui.main

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.model.LivenessStatus
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

class MainPosViewModel : ViewModel() {

    private val _uiState = MutableStateFlow(MainPosUiState())
    val uiState: StateFlow<MainPosUiState> = _uiState.asStateFlow()

    fun onPermissionResult(isGranted: Boolean) {
        _uiState.update { it.copy(isCameraPermissionGranted = isGranted) }
    }

    /**
     * Entry point for frame processing received from CameraX ImageAnalysis.
     * Keeps state lightweight to avoid GC pressure on 1GB RAM POS hardware.
     */
    fun processCameraFrame(imageProxy: ImageProxy) {
        viewModelScope.launch {
            val frameCount = _uiState.value.processedFrameCount + 1

            // Simulated face detection pipeline stub for initial UI & CameraX verification
            // In Step 3, this will invoke ONNX/TFLite face detector & liveness model
            val width = imageProxy.width
            val height = imageProxy.height

            // Simulated face detection (centered rect for scaffold demo)
            val simulatedFace = RectF(
                width * 0.25f,
                height * 0.20f,
                width * 0.75f,
                height * 0.70f
            )

            _uiState.update { current ->
                current.copy(
                    processedFrameCount = frameCount,
                    status = BiometricStatus.FACE_DETECTED,
                    livenessStatus = LivenessStatus.PROCESSING,
                    faceBoundingBox = simulatedFace
                )
            }
        }
    }

    fun resetState() {
        _uiState.update {
            it.copy(
                status = BiometricStatus.IDLE,
                livenessStatus = LivenessStatus.IDLE,
                faceBoundingBox = null,
                errorMessage = null
            )
        }
    }
}
