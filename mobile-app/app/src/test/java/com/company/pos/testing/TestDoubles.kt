package com.company.pos.testing

import androidx.camera.core.ImageProxy
import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.ai.PipelineResult
import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import com.company.pos.data.repository.BiometricRepository
import com.company.pos.data.settings.SettingsStore
import com.company.pos.domain.Money
import com.company.pos.domain.TerminalSettings
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.junit.rules.TestWatcher
import org.junit.runner.Description

/** Routes `Dispatchers.Main` (and so `viewModelScope`) to a controllable test dispatcher. */
@OptIn(ExperimentalCoroutinesApi::class)
class MainDispatcherRule(
    val dispatcher: TestDispatcher = StandardTestDispatcher(),
) : TestWatcher() {
    override fun starting(description: Description) {
        Dispatchers.setMain(dispatcher)
    }

    override fun finished(description: Description) {
        Dispatchers.resetMain()
    }
}

class InMemorySettingsStore(
    initial: TerminalSettings = TerminalSettings(),
) : SettingsStore {
    private val state = MutableStateFlow(initial)

    override val settings: StateFlow<TerminalSettings> = state

    override fun update(transform: (TerminalSettings) -> TerminalSettings) {
        state.update(transform)
    }
}

/** Returns queued pipeline results in order; repeats the last one when the queue runs dry. */
class ScriptedFrameProcessor(
    vararg results: PipelineResult,
) : FaceFrameProcessor {
    private val queue = ArrayDeque(results.toList())
    private var last: PipelineResult = PipelineResult.NoFaceDetected
    var transactions = 0
        private set
    var released = false
        private set
    var failure: RuntimeException? = null

    fun enqueue(vararg results: PipelineResult) {
        queue.addAll(results)
    }

    override fun startNewTransaction() {
        transactions++
    }

    override suspend fun processFrame(imageProxy: ImageProxy): PipelineResult {
        failure?.let { throw it }
        last = queue.removeFirstOrNull() ?: last

        return last
    }

    override fun release() {
        released = true
    }
}

/** Answers every verification with [result] and records what it was asked. */
class RecordingRepository(
    var result: NetworkResult<VerifyResponse> = approved(),
) : BiometricRepository {
    val requests = mutableListOf<Pair<Money, String>>()

    override suspend fun verifyFace(
        embedding: FloatArray,
        amount: Money,
        transactionId: String,
    ): NetworkResult<VerifyResponse> {
        requests += amount to transactionId

        return result
    }

    companion object {
        fun approved(
            name: String? = "Martina",
            mask: String? = "•• 4821",
        ): NetworkResult<VerifyResponse> =
            NetworkResult.Success(VerifyResponse(VerifyResponse.STATUS_AUTHORIZED, true, "t", "u", name, mask, null))

        fun declined(status: String): NetworkResult<VerifyResponse> =
            NetworkResult.Success(VerifyResponse(status, false, null, null, null, null, null))
    }
}
