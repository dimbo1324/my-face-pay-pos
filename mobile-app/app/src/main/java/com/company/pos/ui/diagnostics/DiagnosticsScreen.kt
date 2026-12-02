package com.company.pos.ui.diagnostics

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.ai.Stage
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.ConnectionCheck
import com.company.pos.data.network.ConnectionProblem
import com.company.pos.ui.designsystem.AuroraBackground
import com.company.pos.ui.designsystem.PrimaryButton
import com.company.pos.ui.designsystem.SecondaryButton
import com.company.pos.ui.theme.PosTheme
import kotlin.math.roundToInt

/** What the diagnostics screen can ask for; one object keeps its signature short. */
data class DiagnosticsActions(
    val onRefresh: () -> Unit,
    val onClose: () -> Unit,
    val onRequestReset: () -> Unit,
    val onConfirmReset: () -> Unit,
    val onCancelReset: () -> Unit,
)

/** Resource of the words for a failed connection, testable without Compose. */
object DiagnosticsTexts {
    fun problem(problem: ConnectionProblem): Int =
        when (problem) {
            ConnectionProblem.CERTIFICATE_NOT_TRUSTED -> R.string.diag_conn_cert_untrusted
            ConnectionProblem.CERTIFICATE_MISMATCH -> R.string.diag_conn_cert_mismatch
            ConnectionProblem.TLS_HANDSHAKE -> R.string.diag_conn_tls
            ConnectionProblem.UNREACHABLE -> R.string.diag_conn_unreachable
            ConnectionProblem.TIMEOUT -> R.string.diag_conn_timeout
            ConnectionProblem.HTTP_STATUS -> R.string.diag_conn_http
            ConnectionProblem.NO_ANSWER -> R.string.diag_conn_no_answer
            ConnectionProblem.OTHER -> R.string.diag_conn_other
        }
}

/**
 * The state of the terminal on one screen, for a person standing at it with nothing but the
 * screen. Opened from the settings sheet of a debug build only.
 */
@Composable
fun DiagnosticsScreen(
    state: DiagnosticsState,
    actions: DiagnosticsActions,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors

    AuroraBackground(modifier.testTag("diagnostics-screen")) {
        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(stringResource(R.string.diag_title), style = PosTheme.type.headline, color = colors.textPrimary)

            Row(label = R.string.diag_row_version, value = state.build.versionName)
            Row(label = R.string.diag_row_gateway, value = state.build.gatewayHost)
            Row(label = R.string.diag_row_client_cert, value = yesNo(state.clientCertificatePresent))
            Row(
                label = R.string.diag_row_gateway_ca,
                value =
                    stringResource(
                        if (state.build.gatewayCaConfigured) R.string.diag_ca_configured else R.string.diag_ca_system,
                    ),
            )
            Row(label = R.string.diag_row_pins, value = state.build.pinCount.toString())
            Row(label = R.string.diag_row_clock, value = clockText(state.clock))
            Row(label = R.string.diag_row_connection, value = connectionText(state))
            Row(label = R.string.diag_row_detector, value = yesNo(state.processor.detectorLoaded))
            Row(label = R.string.diag_row_liveness_model, value = yesNo(state.processor.livenessModelLoaded))
            Row(
                label = R.string.diag_row_frame,
                value = state.processor.frameLayout ?: stringResource(R.string.diag_no_frames),
            )
            Row(label = R.string.diag_row_timings, value = timingsText(state))

            state.unresolved?.let { unresolved ->
                Row(
                    label = R.string.diag_row_unresolved,
                    value =
                        stringResource(
                            R.string.diag_unresolved_format,
                            unresolved.requestId.take(UNRESOLVED_ID_CHARS),
                            "${unresolved.amount.currency.code} ${unresolved.amount.minor}",
                            unresolved.ageSeconds,
                        ),
                )
            }

            PrimaryButton(
                text = stringResource(if (state.checking) R.string.diag_checking else R.string.diag_check),
                onClick = actions.onRefresh,
                enabled = !state.checking,
                modifier = Modifier.fillMaxWidth().testTag("diagnostics-check"),
            )

            if (state.build.debug && state.unresolved != null) {
                ResetControls(state.resetStep, actions)
            }

            SecondaryButton(
                text = stringResource(R.string.diag_close),
                onClick = actions.onClose,
                modifier = Modifier.fillMaxWidth().testTag("diagnostics-close"),
            )
        }
    }
}

@Composable
private fun ResetControls(
    step: ResetStep,
    actions: DiagnosticsActions,
) {
    val colors = PosTheme.colors

    when (step) {
        ResetStep.NONE -> {
            SecondaryButton(
                text = stringResource(R.string.diag_reset),
                onClick = actions.onRequestReset,
                modifier = Modifier.fillMaxWidth().testTag("diagnostics-reset"),
            )
        }

        ResetStep.CONFIRMING -> {
            Text(stringResource(R.string.diag_reset_warning), style = PosTheme.type.body, color = colors.textPrimary)
            PrimaryButton(
                text = stringResource(R.string.diag_reset_confirm),
                onClick = actions.onConfirmReset,
                modifier = Modifier.fillMaxWidth().testTag("diagnostics-reset-confirm"),
            )
            SecondaryButton(
                text = stringResource(R.string.diag_reset_cancel),
                onClick = actions.onCancelReset,
                modifier = Modifier.fillMaxWidth().testTag("diagnostics-reset-cancel"),
            )
        }
    }
}

@Composable
private fun Row(
    label: Int,
    value: String,
) {
    val colors = PosTheme.colors

    Column(Modifier.fillMaxWidth()) {
        Text(stringResource(label).uppercase(), style = PosTheme.type.label, color = colors.textSecondary)
        Text(value, style = PosTheme.type.body, color = colors.textPrimary)
    }
}

@Composable
private fun yesNo(value: Boolean) = stringResource(if (value) R.string.diag_yes else R.string.diag_no)

@Composable
private fun clockText(status: ClockStatus): String =
    when (status) {
        ClockStatus.Unknown -> stringResource(R.string.diag_unknown)
        is ClockStatus.InSync -> stringResource(R.string.diag_clock_in_sync, status.skewSeconds)
        is ClockStatus.Skewed -> stringResource(R.string.diag_clock_skewed, status.skewSeconds)
    }

@Composable
private fun connectionText(state: DiagnosticsState): String =
    when (val check = state.connection) {
        null -> {
            stringResource(R.string.diag_conn_untested)
        }

        is ConnectionCheck.Reachable -> {
            stringResource(R.string.diag_conn_ok, check.latencyMs)
        }

        is ConnectionCheck.Failed -> {
            if (check.problem == ConnectionProblem.HTTP_STATUS) {
                stringResource(R.string.diag_conn_http, check.httpStatus ?: 0)
            } else {
                stringResource(DiagnosticsTexts.problem(check.problem))
            }
        }
    }

@Composable
private fun timingsText(state: DiagnosticsState): String =
    if (state.processor.timings.isEmpty()) {
        stringResource(R.string.diag_none)
    } else {
        Stage.entries
            .mapNotNull { stage -> state.processor.timings[stage]?.let { stage to it } }
            .map { (stage, stats) ->
                stringResource(
                    R.string.diag_timing,
                    stage.label,
                    stats.averageMs.roundToInt(),
                    stats.maxMs.roundToInt(),
                )
            }.joinToString("\n")
    }

private const val UNRESOLVED_ID_CHARS = 8
