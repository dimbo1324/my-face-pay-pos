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
import kotlin.random.Random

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

    // Mock data for UI testing scenarios
    private val mockAmounts = listOf("350.00 ₽", "1 250.50 ₽", "89.90 ₽", "14 500.00 ₽", "645.00 ₽", "99 990.00 ₽")
    private val mockNames = listOf("Иван И.", "Александра В.", "Константин Константинопольский", "Елена С.", "А. Смирнов", "User_7721")
    private val mockCards = listOf("•• 8812", "•• 4192", "•• 0034", "•• 7751", "•• 9910", "•• 1234")
    private val mockErrors = listOf("Недостаточно средств", "Банк отклонил операцию", "Превышен лимит", "Лицо не распознано", "Таймаут шлюза")

    init {
        pipeline.startNewTransaction()
        // Randomize the first amount
        _uiState.update { it.copy(paymentAmount = mockAmounts.random()) }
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
            when (val result = repository.verifyFace(embedding = embedding, amount = 350.00)) { 
                is NetworkResult.Success -> {
                    val response = result.data
                    if (response.isAuthorized) {
                        _uiState.update {
                            it.copy(
                                status = BiometricStatus.SUCCESS,
                                customerName = response.customerName ?: mockNames.random(),
                                maskedAccount = response.maskedAccount ?: mockCards.random()
                            )
                        }
                    } else {
                        _uiState.update {
                            it.copy(
                                status = BiometricStatus.FAILED,
                                errorMessage = response.message ?: mockErrors.random()
                            )
                        }
                    }
                }

                is NetworkResult.Timeout -> {
                    _uiState.update {
                        it.copy(
                            status = BiometricStatus.FAILED,
                            errorMessage = mockErrors.random()
                        )
                    }
                }

                is NetworkResult.NetworkError -> {
                    // Test fallback simulation for UI testing with random variants
                    val isSuccess = Random.nextBoolean() // 50% success, 50% fail for testing
                    if (isSuccess) {
                        _uiState.update {
                            it.copy(
                                status = BiometricStatus.SUCCESS,
                                customerName = mockNames.random(),
                                maskedAccount = mockCards.random()
                            )
                        }
                    } else {
                        _uiState.update {
                            it.copy(
                                status = BiometricStatus.FAILED,
                                errorMessage = mockErrors.random()
                            )
                        }
                    }
                }

                is NetworkResult.ApiError -> {
                    _uiState.update {
                        it.copy(
                            status = BiometricStatus.FAILED,
                            errorMessage = mockErrors.random()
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
                errorMessage = null,
                paymentAmount = mockAmounts.random() // Generate new random amount for the next transaction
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
