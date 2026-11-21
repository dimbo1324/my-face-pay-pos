package com.company.pos.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.Currency
import com.company.pos.domain.SmileSensitivity
import com.company.pos.domain.TerminalSettings
import com.company.pos.ui.components.currencyLabels
import com.company.pos.ui.designsystem.PrimaryButton
import com.company.pos.ui.designsystem.SecondaryButton
import com.company.pos.ui.designsystem.SegmentedControl
import com.company.pos.ui.localization.LocalizedContent
import com.company.pos.ui.theme.PosTheme

/** Callbacks of the settings sheet; one object keeps the composable signature readable. */
data class SettingsActions(
    val onLanguage: (AppLanguage) -> Unit,
    val onCurrency: (Currency) -> Unit,
    val onSound: (Boolean) -> Unit,
    val onCameraLens: (CameraLens) -> Unit,
    val onFaceFrame: (Boolean) -> Unit,
    val onDismiss: () -> Unit,
    val onSmile: (Boolean) -> Unit = {},
    val onSmileSensitivity: (SmileSensitivity) -> Unit = {},
    val onDiagnostics: () -> Unit = {},
    val onEnrollment: () -> Unit = {},
    val onVoice: (Boolean) -> Unit = {},
)

/** Cashier settings, opened from the amount screen. Every change applies immediately. */
@Composable
fun SettingsSheet(
    settings: TerminalSettings,
    versionName: String,
    diagnostics: Boolean,
    actions: SettingsActions,
    enrollment: Boolean = false,
) {
    val colors = PosTheme.colors

    ModalBottomSheet(
        onDismissRequest = actions.onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = colors.surfaceStrong,
        modifier = Modifier.testTag("settings-sheet"),
    ) {
        // The sheet is a window of its own and gets the platform context again, so the chosen
        // language is applied once more inside it.
        LocalizedContent(settings.language) {
            SettingsContent(settings, versionName, diagnostics, actions, enrollment)
        }
    }
}

@Composable
private fun SettingsContent(
    settings: TerminalSettings,
    versionName: String,
    diagnostics: Boolean,
    actions: SettingsActions,
    enrollment: Boolean,
) {
    val colors = PosTheme.colors

    Column(
        Modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp)
            .padding(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Text(
            text = stringResource(R.string.settings_title),
            style = PosTheme.type.headline,
            color = colors.textPrimary,
        )
        SettingRow(stringResource(R.string.settings_language)) {
            SegmentedControl(
                AppLanguage.entries,
                settings.language,
                AppLanguage::nativeName,
                actions.onLanguage,
                Modifier.width(300.dp),
            )
        }
        SettingRow(stringResource(R.string.settings_currency)) {
            SegmentedControl(
                Currency.entries,
                settings.currency,
                currencyLabels(),
                actions.onCurrency,
                Modifier.width(320.dp),
            )
        }
        SettingRow(stringResource(R.string.settings_camera)) {
            val front = stringResource(R.string.camera_front)
            val back = stringResource(R.string.camera_back)

            SegmentedControl(
                options = CameraLens.entries,
                selected = settings.cameraLens,
                label = { lens -> if (lens == CameraLens.FRONT) front else back },
                onSelect = actions.onCameraLens,
                modifier = Modifier.width(220.dp),
            )
        }
        ToggleRow(stringResource(R.string.settings_sound), settings.soundEnabled, actions.onSound, "toggle-sound")
        ToggleRow(stringResource(R.string.settings_voice), settings.voicePrompt, actions.onVoice, "toggle-voice")
        if (diagnostics) {
            ToggleRow(
                stringResource(R.string.settings_face_frame),
                settings.showFaceFrame,
                actions.onFaceFrame,
                "toggle-face-frame",
            )
            ToggleRow(
                stringResource(R.string.settings_smile),
                settings.smileRequired,
                actions.onSmile,
                "toggle-smile",
            )
            SettingRow(stringResource(R.string.settings_smile_sensitivity)) {
                val labels =
                    mapOf(
                        SmileSensitivity.LOW to stringResource(R.string.smile_low),
                        SmileSensitivity.MEDIUM to stringResource(R.string.smile_medium),
                        SmileSensitivity.HIGH to stringResource(R.string.smile_high),
                    )

                SegmentedControl(
                    options = SmileSensitivity.entries,
                    selected = settings.smileSensitivity,
                    label = { labels.getValue(it) },
                    onSelect = actions.onSmileSensitivity,
                    modifier = Modifier.width(260.dp),
                )
            }
        }
        if (diagnostics) {
            SecondaryButton(
                text = stringResource(R.string.diag_title),
                onClick = actions.onDiagnostics,
                modifier = Modifier.fillMaxWidth().testTag("open-diagnostics"),
            )
        }
        if (enrollment) {
            SecondaryButton(
                text = stringResource(R.string.enr_title),
                onClick = actions.onEnrollment,
                modifier = Modifier.fillMaxWidth().testTag("open-enrollment"),
            )
        }
        Text(
            text = stringResource(R.string.settings_version, versionName),
            style = PosTheme.type.label,
            color = colors.textTertiary,
        )
        PrimaryButton(
            text = stringResource(R.string.settings_done),
            onClick = actions.onDismiss,
            modifier = Modifier.fillMaxWidth().testTag("settings-done"),
        )
    }
}

@Composable
private fun SettingRow(
    title: String,
    control: @Composable () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(text = title.uppercase(), style = PosTheme.type.label, color = PosTheme.colors.textSecondary)
        control()
    }
}

@Composable
private fun ToggleRow(
    title: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    tag: String,
) {
    val colors = PosTheme.colors

    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(text = title, style = PosTheme.type.body, color = colors.textPrimary, modifier = Modifier.weight(1f))
        Switch(
            checked = checked,
            onCheckedChange = onChange,
            colors =
                SwitchDefaults.colors(
                    checkedTrackColor = colors.accentDeep,
                    checkedThumbColor = colors.textPrimary,
                ),
            modifier = Modifier.testTag(tag),
        )
    }
}
