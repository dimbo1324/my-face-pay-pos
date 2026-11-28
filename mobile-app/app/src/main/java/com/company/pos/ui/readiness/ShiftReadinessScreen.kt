package com.company.pos.ui.readiness

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Error
import androidx.compose.material.icons.rounded.HourglassTop
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.readiness.ItemResult
import com.company.pos.domain.readiness.ReadinessItem
import com.company.pos.domain.readiness.Verdict
import com.company.pos.ui.designsystem.AuroraBackground
import com.company.pos.ui.designsystem.GlassPanel
import com.company.pos.ui.designsystem.PrimaryButton
import com.company.pos.ui.designsystem.SecondaryButton
import com.company.pos.ui.feedback.Cue
import com.company.pos.ui.feedback.LocalFeedback
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** What the readiness screen can ask for. */
data class ReadinessActions(
    val onRun: () -> Unit,
    val onClose: () -> Unit,
)

/**
 * The five checks of a shift on one screen, each with its verdict and what it saw, and one
 * overall verdict. Opened from the settings sheet in every build; it only reads and plays a
 * test sound, so a cashier may run it at any time. The cue of the verdict plays once at the end,
 * through the same player as the checkout, so "sound off" in the settings stays silent.
 */
@Composable
fun ShiftReadinessScreen(
    state: ReadinessState,
    actions: ReadinessActions,
    modifier: Modifier = Modifier,
    zone: ZoneId = ZoneId.systemDefault(),
) {
    val colors = PosTheme.colors
    val feedback = LocalFeedback.current
    val report = state.report

    LaunchedEffect(report) {
        report?.let { feedback.play(if (it.verdict == Verdict.FAIL) Cue.FAILURE else Cue.SUCCESS) }
    }

    AuroraBackground(modifier.testTag("readiness-screen")) {
        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(stringResource(R.string.ready_title), style = PosTheme.type.headline, color = colors.textPrimary)

            if (report == null) {
                Text(
                    stringResource(if (state.running) R.string.ready_running else R.string.ready_intro),
                    style = PosTheme.type.body,
                    color = colors.textSecondary,
                    modifier = Modifier.testTag("readiness-intro"),
                )
            } else {
                Column(Modifier.testTag("readiness-verdict")) {
                    Text(
                        stringResource(ReadinessTexts.verdict(report.verdict)),
                        style = PosTheme.type.title,
                        color = verdictColor(report.verdict),
                    )
                    Text(
                        stringResource(R.string.ready_finished_at, clockTime(report.finishedAtEpochSecond, zone)),
                        style = PosTheme.type.caption,
                        color = colors.textTertiary,
                    )
                }
            }

            ReadinessItem.entries.forEach { item -> ItemPanel(item, state.results[item], state.running) }

            PrimaryButton(
                text =
                    stringResource(
                        when {
                            state.running -> R.string.ready_running
                            report != null -> R.string.ready_run_again
                            else -> R.string.ready_run
                        },
                    ),
                onClick = actions.onRun,
                enabled = !state.running,
                modifier = Modifier.fillMaxWidth().testTag("readiness-run"),
            )
            SecondaryButton(
                text = stringResource(R.string.ready_close),
                onClick = actions.onClose,
                modifier = Modifier.fillMaxWidth().testTag("readiness-close"),
            )
        }
    }
}

@Composable
private fun ItemPanel(
    item: ReadinessItem,
    result: ItemResult?,
    running: Boolean,
) {
    val colors = PosTheme.colors

    GlassPanel(
        modifier = Modifier.fillMaxWidth().testTag("readiness-item-${item.name.lowercase()}"),
        shape = PosShapes.Card,
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.Start,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            VerdictIcon(result?.verdict, waiting = running && result == null)
            Text(stringResource(ReadinessTexts.item(item)), style = PosTheme.type.title, color = colors.textPrimary)
        }

        if (result == null) {
            Text(
                stringResource(if (running) R.string.ready_pending else R.string.ready_not_run),
                style = PosTheme.type.body,
                color = colors.textTertiary,
            )
        } else {
            result.findings.forEach { finding ->
                Text(
                    resolve(ReadinessTexts.finding(finding)),
                    style = PosTheme.type.body,
                    color =
                        if (finding.verdict ==
                            Verdict.PASS
                        ) {
                            colors.textSecondary
                        } else {
                            verdictColor(finding.verdict)
                        },
                )
            }
        }
    }
}

@Composable
private fun VerdictIcon(
    verdict: Verdict?,
    waiting: Boolean,
) {
    val colors = PosTheme.colors
    val (icon, tint) =
        when (verdict) {
            Verdict.PASS -> Icons.Rounded.CheckCircle to colors.success
            Verdict.WARN -> Icons.Rounded.Warning to colors.caution
            Verdict.FAIL -> Icons.Rounded.Error to colors.danger
            null -> Icons.Rounded.HourglassTop to if (waiting) colors.accent else colors.textTertiary
        }
    val description =
        verdict?.let { stringResource(ReadinessTexts.verdict(it)) } ?: stringResource(R.string.ready_pending)

    Icon(icon, contentDescription = description, tint = tint, modifier = Modifier.size(24.dp))
}

@Composable
private fun verdictColor(verdict: Verdict): Color =
    when (verdict) {
        Verdict.PASS -> PosTheme.colors.success
        Verdict.WARN -> PosTheme.colors.caution
        Verdict.FAIL -> PosTheme.colors.danger
    }

@Composable
private fun resolve(text: ReadinessText): String {
    val args = text.args.map { if (it is ReadinessText) resolve(it) else it }

    return stringResource(text.res, *args.toTypedArray())
}

/** Local wall time with seconds and the offset, so a screenshot says exactly when it was taken. */
private fun clockTime(
    epochSecond: Long,
    zone: ZoneId,
): String = TIME.format(Instant.ofEpochSecond(epochSecond).atZone(zone))

private val TIME: DateTimeFormatter = DateTimeFormatter.ofPattern("HH:mm:ss xxx")
