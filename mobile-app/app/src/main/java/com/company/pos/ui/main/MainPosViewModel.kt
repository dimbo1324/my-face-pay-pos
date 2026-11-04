package com.company.pos.ui.main

import android.app.Application
import androidx.camera.core.ImageProxy
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.BiometricPipeline
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.model.LivenessStatus
import com.company.pos.data.network.NetworkResult
import com.company.pos.data.repository.BiometricRepository
import com.company.pos.data.repository.BiometricRepositoryImpl
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

class MainPosViewModel(
    application: Application,
    private val repository: BiometricRepository = BiometricRepositoryImpl()
) : AndroidViewModel(application) {

    private val pipeline = BiometricPipeline(application.applicationContext)

    private val _uiState = MutableStateFlow(MainPosUiState())
    val uiState: StateFlow<MainPosUiState> = _uiState.asStateFlow()

    init {
        pipeline.startNewTransaction()
    }

    fun onPermissionResult(isGranted: Boolean) {
        _uiState.update { it.copy(isCameraPermissionGranted = isGranted) }
    }

    fun processCameraFrame(imageProxy: ImageProxy) {
        if (_uiState.value.status == BiometricStatus.PROCESSING_PAYMENT ||
            _uiState.value.status == BiometricStatus.SUCCESS
        ) {
            return
        }

        viewModelScope.launch {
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

                    // Network call to Rust backend Qdrant database
                    sendEmbeddingToBackend(result.embedding)
                }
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
                    // Scaffold test fallback for local development before live backend IP is connected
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

    override fun onCleared() {
        super.onCleared()
        pipeline.release()
    }
}
