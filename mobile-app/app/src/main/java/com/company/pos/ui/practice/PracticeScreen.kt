package com.company.pos.ui.practice

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.RefusalReason
import com.company.pos.ui.designsystem.GlassPanel
import com.company.pos.ui.designsystem.IconCircleButton
import com.company.pos.ui.payment.FaceHint
import com.company.pos.ui.payment.PaymentUiState.Phase
import com.company.pos.ui.payment.components.DebugFaceBox
import com.company.pos.ui.payment.components.ScanOverlay
import com.company.pos.ui.payment.rememberEngagement
import com.company.pos.ui.theme.PosTheme

/**
 * The practice screen of a debug build: the live camera with the face oval and frame, and three
 * lines that say what the terminal sees — the face, the smile and the server's last answer — plus
 * the analysed frame rate. It never shows a result screen and never charges. Pure: state in,
 * events out.
 */
@Composable
fun PracticeScreen(
    state: PracticeUiState,
    onServerCheck: (Boolean) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
    camera: @Composable () -> Unit,
) {
    val phase =
        when (state.who) {
            PracticeFace.NONE -> Phase.WaitingForFace
            PracticeFace.ONE -> Phase.Aligning(state.hint)
            PracticeFace.SEVERAL -> Phase.Aligning(FaceHint.ONE_PERSON)
        }
    val engaged = rememberEngagement(phase)
    var origin by remember { mutableStateOf(Offset.Zero) }
    var topEdge by remember { mutableFloatStateOf(Float.NaN) }
    var bottomEdge by remember { mutableFloatStateOf(Float.NaN) }
    val freeArea = {
        if (topEdge.isNaN() || bottomEdge.isNaN()) {
            null
        } else {
            Rect(0f, topEdge - origin.y, Float.MAX_VALUE, bottomEdge - origin.y)
        }
    }

    Box(
        modifier
            .fillMaxSize()
            .background(PosTheme.colors.background)
            .onGloballyPositioned { origin = it.positionInRoot() }
            .testTag("screen-practice"),
    ) {
        camera()
        ScanOverlay(phase = phase, engaged = engaged, smile = state.smile, freeArea = freeArea, face = state.face)
        state.face?.let { DebugFaceBox(it) }

        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .padding(horizontal = 16.dp, vertical = 12.dp),
        ) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .onGloballyPositioned { topEdge = it.boundsInRoot().bottom },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconCircleButton(
                    icon = Icons.Rounded.Close,
                    contentDescription = stringResource(R.string.cd_close_practice),
                    onClick = onClose,
                    modifier = Modifier.testTag("practice-close"),
                )
                Spacer(Modifier.width(12.dp))
                Text(
                    text = stringResource(R.string.practice_title),
                    style = PosTheme.type.title,
                    color = PosTheme.colors.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    text =
                        state.framesPerSecond?.let { stringResource(R.string.practice_fps, it) }
                            ?: stringResource(R.string.practice_fps_none),
                    style = PosTheme.type.label,
                    color = PosTheme.colors.textSecondary,
                    modifier = Modifier.testTag("practice-fps"),
                )
            }
            Spacer(Modifier.weight(1f))
            GlassPanel(
                Modifier
                    .fillMaxWidth()
                    .onGloballyPositioned { bottomEdge = it.boundsInRoot().top }
                    .testTag("practice-status"),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
                horizontalAlignment = Alignment.Start,
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                StatusLine(R.string.practice_label_face, faceText(state), faceColor(state), "practice-face")
                StatusLine(R.string.practice_label_smile, smileText(state), smileColor(state), "practice-smile")
                StatusLine(
                    R.string.practice_label_server,
                    checkText(state.check),
                    checkColor(state.check),
                    "practice-server",
                )
                Spacer(Modifier.height(2.dp))
                ServerSwitch(checked = state.check != PracticeCheck.Off, onChange = onServerCheck)
            }
        }
    }
}

@Composable
private fun StatusLine(
    label: Int,
    value: String,
    color: Color,
    tag: String,
) {
    Row(Modifier.fillMaxWidth().testTag(tag), verticalAlignment = Alignment.CenterVertically) {
        Text(
            text = stringResource(label),
            style = PosTheme.type.label,
            color = PosTheme.colors.textSecondary,
            modifier = Modifier.width(LABEL_WIDTH),
        )
        Text(
            text = value,
            style = PosTheme.type.body,
            color = color,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ServerSwitch(
    checked: Boolean,
    onChange: (Boolean) -> Unit,
) {
    val colors = PosTheme.colors

    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 40.dp)
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange)
            .testTag("practice-server-switch"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = stringResource(R.string.practice_server_switch),
            style = PosTheme.type.body,
            color = colors.textPrimary,
            modifier = Modifier.weight(1f),
        )
        Switch(
            checked = checked,
            onCheckedChange = null,
            colors =
                SwitchDefaults.colors(
                    checkedTrackColor = colors.accentDeep,
                    checkedThumbColor = if (colors.isLight) colors.surfaceStrong else colors.textPrimary,
                    uncheckedTrackColor = colors.surface,
                    uncheckedThumbColor = colors.textSecondary,
                ),
        )
    }
}

@Composable
private fun faceText(state: PracticeUiState): String =
    when (state.who) {
        PracticeFace.NONE -> stringResource(R.string.practice_face_none)
        PracticeFace.SEVERAL -> stringResource(R.string.practice_face_several)
        PracticeFace.ONE -> state.hint?.let { stringResource(it.text()) } ?: stringResource(R.string.practice_face_ok)
    }

@Composable
private fun faceColor(state: PracticeUiState): Color =
    when {
        state.who == PracticeFace.ONE && state.hint == null -> PosTheme.colors.success
        state.who == PracticeFace.NONE -> PosTheme.colors.textPrimary
        else -> PosTheme.colors.caution
    }

@Composable
private fun smileText(state: PracticeUiState): String =
    when {
        state.who != PracticeFace.ONE -> stringResource(R.string.practice_smile_no_face)
        state.smileStatus == PracticeSmile.CONFIRMED -> stringResource(R.string.practice_smile_confirmed)
        state.smileStatus == PracticeSmile.CALIBRATING -> stringResource(R.string.practice_smile_calibrating)
        else -> stringResource(R.string.practice_smile_waiting, (state.smile.level * PERCENT).toInt())
    }

@Composable
private fun smileColor(state: PracticeUiState): Color =
    if (state.who == PracticeFace.ONE && state.smileStatus == PracticeSmile.CONFIRMED) {
        PosTheme.colors.success
    } else {
        PosTheme.colors.textPrimary
    }

@Composable
private fun checkText(check: PracticeCheck): String =
    when (check) {
        PracticeCheck.Off -> stringResource(R.string.practice_server_off)
        PracticeCheck.Waiting -> stringResource(R.string.practice_server_waiting)
        PracticeCheck.Checking -> stringResource(R.string.practice_server_checking)
        is PracticeCheck.Matched -> stringResource(R.string.practice_server_matched, check.reference)
        PracticeCheck.NotFound -> stringResource(R.string.practice_server_not_found)
        PracticeCheck.Ambiguous -> stringResource(R.string.practice_server_ambiguous)
        is PracticeCheck.Refused -> stringResource(check.reason.text())
    }

@Composable
private fun checkColor(check: PracticeCheck): Color =
    when (check) {
        is PracticeCheck.Matched -> PosTheme.colors.success
        is PracticeCheck.Refused, PracticeCheck.NotFound, PracticeCheck.Ambiguous -> PosTheme.colors.danger
        else -> PosTheme.colors.textPrimary
    }

private fun FaceHint.text(): Int =
    when (this) {
        FaceHint.MOVE_CLOSER -> R.string.hint_closer
        FaceHint.MOVE_BACK -> R.string.hint_back
        FaceHint.CENTER_FACE -> R.string.hint_center
        FaceHint.ONE_PERSON -> R.string.hint_one_person
    }

private fun RefusalReason.text(): Int =
    when (this) {
        RefusalReason.LIVENESS -> R.string.practice_server_liveness
        RefusalReason.QUALITY -> R.string.practice_server_quality
        RefusalReason.RATE_LIMITED -> R.string.practice_server_rate_limited
        RefusalReason.REPLAYED -> R.string.practice_server_replayed
        RefusalReason.UNAVAILABLE -> R.string.practice_server_unavailable
    }

private val LABEL_WIDTH = 72.dp

private const val PERCENT = 100
