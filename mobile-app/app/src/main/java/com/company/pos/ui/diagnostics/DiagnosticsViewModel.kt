package com.company.pos.ui.diagnostics

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.company.pos.ai.ProcessorDiagnostics
import com.company.pos.data.network.ClockMonitor
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.ConnectionCheck
import com.company.pos.data.network.ConnectionProbe
import com.company.pos.data.network.WallClock
import com.company.pos.data.pending.PendingPaymentStore
import com.company.pos.domain.Money
import com.company.pos.domain.PendingPayment
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import timber.log.Timber

/**
 * What is configured in this build; nothing in it is a secret. The gateway CA and the pins are
 * public values, and only their presence is shown.
 */
data class BuildFacts(
    val versionName: String,
    val gatewayHost: String,
    val gatewayCaConfigured: Boolean,
    val pinCount: Int,
    val debug: Boolean,
)

/** An unresolved sale as the diagnostics screen shows it: enough to recognise it, no more. */
data class UnresolvedPayment(
    val requestId: String,
    val amount: Money,
    val ageSeconds: Long,
)

/** Where the two steps of resetting an unresolved sale stand. */
enum class ResetStep { NONE, CONFIRMING }

data class DiagnosticsState(
    val build: BuildFacts,
    val clientCertificatePresent: Boolean,
    val clock: ClockStatus,
    val connection: ConnectionCheck?,
    val checking: Boolean,
    val processor: ProcessorDiagnostics,
    val unresolved: UnresolvedPayment?,
    val resetStep: ResetStep,
)

/**
 * Everything a person at the terminal needs to tell why it does not work: the build, the device
 * identity, the gateway, the clock, the models and the timings of the pipeline, and the sale
 * that is waiting for an answer. Nothing biometric and no secret is shown or logged.
 *
 * The only action that changes anything is resetting an unresolved sale, and only in a debug
 * build and after a second confirmation: it forgets a sale that may have charged the customer.
 */
class DiagnosticsViewModel(
    private val build: BuildFacts,
    private val identityPresent: () -> Boolean,
    private val processor: () -> ProcessorDiagnostics,
    private val connection: ConnectionProbe,
    private val clockMonitor: ClockMonitor,
    private val pendingPayments: PendingPaymentStore,
    private val wallClock: WallClock,
) : ViewModel() {
    private val local =
        MutableStateFlow(
            Local(
                identity = identityPresent(),
                connection = null,
                checking = false,
                processor = ProcessorDiagnostics.NONE,
                resetStep = ResetStep.NONE,
            ),
        )

    val state: StateFlow<DiagnosticsState> =
        combine(local, clockMonitor.status, pendingPayments.pending, ::assemble)
            .stateIn(
                viewModelScope,
                SharingStarted.Eagerly,
                assemble(local.value, clockMonitor.status.value, pendingPayments.pending.value),
            )

    private fun assemble(
        local: Local,
        clock: ClockStatus,
        pending: PendingPayment?,
    ) = DiagnosticsState(
        build = build,
        clientCertificatePresent = local.identity,
        clock = clock,
        connection = local.connection,
        checking = local.checking,
        processor = local.processor,
        unresolved =
            pending?.let {
                UnresolvedPayment(
                    it.request.requestId,
                    it.amount,
                    (wallClock.now().epochSecond - it.createdAtEpochSeconds).coerceAtLeast(0),
                )
            },
        resetStep = if (pending == null) ResetStep.NONE else local.resetStep,
    )

    /** Measures the clock and the connection again and re-reads the pipeline. */
    fun refresh() {
        if (local.value.checking) {
            return
        }

        local.update { it.copy(checking = true) }
        viewModelScope.launch {
            try {
                clockMonitor.refresh()

                val check = connection.check()

                local.update {
                    it.copy(identity = identityPresent(), connection = check, processor = processor())
                }
            } catch (error: CancellationException) {
                throw error
            } finally {
                local.update { it.copy(checking = false) }
            }
        }
    }

    /** First step of forgetting an unresolved sale; only in a debug build. */
    fun requestReset() {
        if (build.debug && state.value.unresolved != null) {
            local.update { it.copy(resetStep = ResetStep.CONFIRMING) }
        }
    }

    fun cancelReset() {
        local.update { it.copy(resetStep = ResetStep.NONE) }
    }

    /**
     * Second step: the unresolved sale is forgotten. The sale may have been charged: the cashier
     * must have checked with the bank, and the log says that this was done by hand.
     */
    fun confirmReset() {
        val unresolved = state.value.unresolved

        if (!build.debug || unresolved == null || local.value.resetStep != ResetStep.CONFIRMING) {
            return
        }

        viewModelScope.launch {
            val cleared = pendingPayments.clear(unresolved.requestId)

            Timber.w("unresolved payment reset by hand: request=%s cleared=%s", unresolved.requestId, cleared)
            local.update { it.copy(resetStep = ResetStep.NONE) }
        }
    }

    /** The parts of the state that only this screen holds. */
    private data class Local(
        val identity: Boolean,
        val connection: ConnectionCheck?,
        val checking: Boolean,
        val processor: ProcessorDiagnostics,
        val resetStep: ResetStep,
    )
}
