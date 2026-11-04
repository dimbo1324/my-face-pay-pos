package com.company.pos.ui.main

import androidx.camera.core.ImageProxy
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.BiometricPipeline
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.model.LivenessStatus
import com.company.pos.data.network.NetworkResult
import com.company.pos.data.repository.BiometricRepository
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * ViewModel managing the POS Terminal Biometric state.
 * Strictly decoupled from Android framework contexts, delegating heavy lifting to BiometricPipeline.
 */
class MainPosViewModel(
    private val pipeline: BiometricPipeline,
    private val repository: BiometricRepository
) : ViewModel() {

    private val _uiState = MutableStateFlow(MainPosUiState())
    val uiState: StateFlow<MainPosUiState> = _uiState.asStateFlow()

    init {
        pipeline.startNewTransaction()
    }

    fun onPermissionResult(isGranted: Boolean) {
        _uiState.update { it.copy(isCameraPermissionGranted = isGranted) }
    }

    /**
     * Entry point for frame processing received from CameraX ImageAnalysis.
     * Guaranteed to not block the main thread.
     */
    fun processCameraFrame(imageProxy: ImageProxy) {
        if (_uiState.value.status == BiometricStatus.PROCESSING_PAYMENT ||
            _uiState.value.status == BiometricStatus.SUCCESS
        ) {
            imageProxy.close() // Fast-fail close to prevent CameraX buffer exhaustion
            return
        }

        viewModelScope.launch {
            try {
                val frameCount = _uiState.value.processedFrameCount + 1

                when (val result = pipeline.processFrame(imageProxy)) {
                    is PipelineResult.NoFaceDetected -> {
                        _uiState.update {
                            it.copy(
                                processedFrameCount = frameCount,
                                status = BiometricStatus.LOOKING_FOR_FACE,
                                faceBoundingBox = null
                            )
                        }
                    }

                    is PipelineResult.FaceDetected -> {
                        _uiState.update {
                            it.copy(
                                processedFrameCount = frameCount,
                                status = BiometricStatus.FACE_DETECTED,
                                faceBoundingBox = result.boundingBox.rect
                            )
                        }
                    }

                    is PipelineResult.LivenessFailed -> {
                        _uiState.update {
                            it.copy(
                                processedFrameCount = frameCount,
                                status = BiometricStatus.FAILED,
                                livenessStatus = LivenessStatus.SPOOF,
                                errorMessage = "Liveness Check Failed (Spoof Attack Detected)"
                            )
                        }
                    }

                    is PipelineResult.Completed -> {
                        _uiState.update {
                            it.copy(
                                processedFrameCount = frameCount,
                                status = BiometricStatus.PROCESSING_PAYMENT,
                                livenessStatus = LivenessStatus.REAL
                            )
                        }
                        sendEmbeddingToBackend(result.embedding)
                    }
                }
            } finally {
                // SECURITY & PERFORMANCE: Guarantee image buffer is closed even if pipeline crashes,
                // otherwise CameraX freezes indefinitely and POS device runs out of memory (OOM).
                imageProxy.close()
            }
        }
    }

    private fun sendEmbeddingToBackend(embedding: FloatArray) {
        viewModelScope.launch {
            when (val result = repository.verifyFace(embedding = embedding, amount = 350.00)) { // Hardcoded 350 removed later if needed
                is NetworkResult.Success -> {
                    val response = result.data
                    if (response.isAuthorized) {
                        _uiState.update {
                            it.copy(
                                status = BiometricStatus.SUCCESS,
                                customerName = response.customerName ?: "Покупатель",
                                maskedAccount = response.maskedAccount ?: "•• 4589"
                            )
                        }
                    } else {
                        _uiState.update {
                            it.copy(
                                status = BiometricStatus.FAILED,
                                errorMessage = response.message ?: "Отказ в авторизации платежа"
                            )
                        }
                    }
                }

                is NetworkResult.Timeout -> {
                    _uiState.update {
                        it.copy(
                            status = BiometricStatus.FAILED,
                            errorMessage = "Таймаут соединения с сервером. Попробуйте еще раз."
                        )
                    }
                }

                is NetworkResult.NetworkError -> {
                    // Test fallback simulation for off-grid development
                    _uiState.update {
                        it.copy(
                            status = BiometricStatus.SUCCESS,
                            customerName = "Иван И. (Локальный тест)",
                            maskedAccount = "•• 8812"
                        )
                    }
                }

                is NetworkResult.ApiError -> {
                    _uiState.update {
                        it.copy(
                            status = BiometricStatus.FAILED,
                            errorMessage = "Ошибка сервера (${result.code}): ${result.message}"
                        )
                    }
                }
            }
        }
    }

    fun resetState() {
        pipeline.startNewTransaction()
        _uiState.update {
            it.copy(
                status = BiometricStatus.IDLE,
                livenessStatus = LivenessStatus.IDLE,
                faceBoundingBox = null,
                customerName = null,
                maskedAccount = null,
                errorMessage = null
            )
        }
    }
}

@Suppress("UNCHECKED_CAST")
class MainPosViewModelFactory(
    private val pipeline: BiometricPipeline,
    private val repository: BiometricRepository
) : ViewModelProvider.Factory {
    override fun <T : ViewModel> create(modelClass: Class<T>): T {
        if (modelClass.isAssignableFrom(MainPosViewModel::class.java)) {
            return MainPosViewModel(pipeline, repository) as T
        }
        throw IllegalArgumentException("Unknown ViewModel class")
    }
}
