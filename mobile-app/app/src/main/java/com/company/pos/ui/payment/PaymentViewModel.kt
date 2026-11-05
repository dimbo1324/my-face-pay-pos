package com.company.pos.ui.payment

import androidx.camera.core.ImageProxy
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.BiometricPipeline
import com.company.pos.ai.PipelineResult
import com.company.pos.data.repository.BiometricRepository
import com.company.pos.domain.AmountProvider
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import com.company.pos.ui.payment.PaymentUiState.Phase

class PaymentViewModel(
    private val pipeline: BiometricPipeline,
    private val repository: BiometricRepository,
    private val amounts: AmountProvider,
) : ViewModel() {

    private val _state = MutableStateFlow(
        PaymentUiState(
            amount = amounts.current(),
            currency = "₽",
            language = "ru"
        )
    )
    val state: StateFlow<PaymentUiState> = _state.asStateFlow()

    private val hintStabilizer = HintStabilizer()
    private val inFlight = AtomicBoolean(false)
    private var transactionId: String = UUID.randomUUID().toString()
    private var resetJob: Job? = null

    init {
        pipeline.startNewTransaction()
    }

    /** Точка входа для кадров CameraX. Всегда закрывает кадр. */
    fun onFrame(image: ImageProxy) {
        // Пока показываем результат или идёт оплата — кадры выбрасываем.
        if (_state.value.phase.isBusyOrFinal()) {
            image.close()
            return
        }
        // Не запускаем второй расчёт, пока идёт первый.
        if (!inFlight.compareAndSet(false, true)) {
            image.close()
            return
        }
        viewModelScope.launch {
            try {
                handle(pipeline.processFrame(image))
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                finish(Phase.Failure(FailureReason.Unknown), FAILURE_HOLD_MS)
            } finally {
                inFlight.set(false)
                image.close()
            }
        }
    }

    private suspend fun handle(result: PipelineResult) {
        when (result) {
            PipelineResult.NoFaceDetected -> {
                hintStabilizer.reset()
                _state.update { it.copy(phase = Phase.WaitingForFace, face = null) }
            }

            is PipelineResult.FaceDetected -> {
                val frame = FrameSpec(
                    width = result.frameWidth,
                    height = result.frameHeight,
                    mirrored = FRONT_CAMERA_MIRRORED
                )
                val rect = result.boundingBox.rect
                val box = FaceBox(rect.left, rect.top, rect.right, rect.bottom)
                val hint = hintStabilizer.submit(FaceHintResolver.resolve(box, frame))
                _state.update {
                    it.copy(phase = Phase.Aligning(hint), face = FaceTracking(box, frame))
                }
            }

            is PipelineResult.LivenessFailed ->
                finish(Phase.Failure(FailureReason.NotRecognized), FAILURE_HOLD_MS)

            is PipelineResult.Completed -> {
                hintStabilizer.reset()
                _state.update { it.copy(phase = Phase.Processing, face = null) }
                val response = repository.verifyFace(
                    embedding = result.embedding,
                    amountMinor = _state.value.amount.minor,
                    transactionId = transactionId
                )
                val phase = response.toPhase()
                finish(phase, if (phase is Phase.Success) SUCCESS_HOLD_MS else FAILURE_HOLD_MS)
            }
        }
    }

    private fun finish(phase: Phase, holdMs: Long) {
        _state.update { it.copy(phase = phase, face = null) }
        resetJob?.cancel()
        resetJob = viewModelScope.launch {
            delay(holdMs)
            reset()
        }
    }

    /** Автосброс по таймеру и ручной сброс из служебного меню. */
    fun reset() {
        resetJob?.cancel()
        hintStabilizer.reset()
        pipeline.startNewTransaction()
        transactionId = UUID.randomUUID().toString()
        _state.update { it.copy(amount = amounts.next(it.currency)) }
    }

    fun setLanguage(langCode: String) {
        _state.update { it.copy(language = langCode) }
    }

    fun setCurrency(symbol: String) {
        _state.update {
            it.copy(
                currency = symbol,
                amount = amounts.current(symbol)
            )
        }
    }

    private fun Phase.isBusyOrFinal(): Boolean =
        this is Phase.Processing || this is Phase.Success || this is Phase.Failure

    private companion object {
        const val SUCCESS_HOLD_MS = 3_500L
        const val FAILURE_HOLD_MS = 4_000L

        // CameraPreview использует фронтальную камеру; её кадр анализа не зеркалится автоматически.
        const val FRONT_CAMERA_MIRRORED = true
    }
}

@Suppress("UNCHECKED_CAST")
class PaymentViewModelFactory(
    private val pipeline: BiometricPipeline,
    private val repository: BiometricRepository,
    private val amounts: AmountProvider,
) : ViewModelProvider.Factory {
    override fun <T : ViewModel> create(modelClass: Class<T>): T {
        if (modelClass.isAssignableFrom(PaymentViewModel::class.java)) {
            return PaymentViewModel(pipeline, repository, amounts) as T
        }
        throw IllegalArgumentException("Unknown ViewModel class")
    }
}