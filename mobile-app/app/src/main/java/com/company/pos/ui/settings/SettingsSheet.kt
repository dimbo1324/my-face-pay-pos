package com.company.pos.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.CenterFocusStrong
import androidx.compose.material.icons.rounded.MonitorHeart
import androidx.compose.material.icons.rounded.PersonAddAlt1
import androidx.compose.material.icons.rounded.TaskAlt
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.Currency
import com.company.pos.domain.DetectorInput
import com.company.pos.domain.PaymentFlow
import com.company.pos.domain.SmileCheck
import com.company.pos.domain.SmileSensitivity
import com.company.pos.domain.TerminalSettings
import com.company.pos.domain.ThemeMode
import com.company.pos.ui.components.currencyLabels
import com.company.pos.ui.designsystem.GlassPanel
import com.company.pos.ui.designsystem.PrimaryButton
import com.company.pos.ui.designsystem.SecondaryButton
import com.company.pos.ui.designsystem.SegmentedControl
import com.company.pos.ui.localization.LocalizedContent
import com.company.pos.ui.theme.PosShapes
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
    val onSmileHold: (Int) -> Unit = {},
    val onPaymentFlow: (PaymentFlow) -> Unit = {},
    val onDetectorInput: (Int) -> Unit = {},
    val onPrintReceipt: (Boolean) -> Unit = {},
    val onDiagnostics: () -> Unit = {},
    val onEnrollment: () -> Unit = {},
    val onPractice: () -> Unit = {},
    val onVoice: (Boolean) -> Unit = {},
    val onThemeMode: (ThemeMode) -> Unit = {},
    val onAccent: (AccentPalette) -> Unit = {},
    val onExchangeHint: (Boolean) -> Unit = {},
    val onReadiness: () -> Unit = {},
)

/** Cashier settings, opened from the amount screen. Every change applies immediately. */
@Composable
fun SettingsSheet(
    settings: TerminalSettings,
    versionName: String,
    diagnostics: Boolean,
    actions: SettingsActions,
    enrollment: Boolean = false,
    readiness: Boolean = false,
    practice: Boolean = false,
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
            SettingsContent(settings, versionName, diagnostics, actions, enrollment, readiness, practice)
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
    readiness: Boolean,
    practice: Boolean,
) {
    val colors = PosTheme.colors

    Column(
        Modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp)
            .padding(bottom = 24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(
            text = stringResource(R.string.settings_title),
            style = PosTheme.type.headline,
            color = colors.textPrimary,
            modifier = Modifier.padding(horizontal = 4.dp),
        )
        SettingsCard {
            SettingRow(stringResource(R.string.settings_language)) {
                SegmentedControl(
                    AppLanguage.entries,
                    settings.language,
                    AppLanguage::nativeName,
                    actions.onLanguage,
                    Modifier.fillMaxWidth(),
                )
            }
            SettingRow(stringResource(R.string.settings_currency)) {
                SegmentedControl(
                    Currency.entries,
                    settings.currency,
                    currencyLabels(),
                    actions.onCurrency,
                    Modifier.fillMaxWidth(),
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
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        SettingsCard {
            SettingRow(stringResource(R.string.settings_theme)) {
                val dark = stringResource(R.string.theme_dark)
                val light = stringResource(R.string.theme_light)

                SegmentedControl(
                    options = ThemeMode.entries,
                    selected = settings.themeMode,
                    label = { mode -> if (mode == ThemeMode.DARK) dark else light },
                    onSelect = actions.onThemeMode,
                    modifier = Modifier.fillMaxWidth().testTag("theme-mode"),
                )
            }
            SettingRow(stringResource(R.string.settings_accent)) {
                AccentPicker(settings.themeMode, settings.accent, actions.onAccent)
            }
        }
        SettingsCard(spacing = 0.dp) {
            ToggleRow(stringResource(R.string.settings_sound), settings.soundEnabled, actions.onSound, "toggle-sound")
            CardDivider()
            ToggleRow(stringResource(R.string.settings_voice), settings.voicePrompt, actions.onVoice, "toggle-voice")
            CardDivider()
            ToggleRow(
                stringResource(R.string.settings_exchange_hint),
                settings.showExchangeHint,
                actions.onExchangeHint,
                "toggle-exchange-hint",
            )
            if (diagnostics) {
                CardDivider()
                ToggleRow(
                    stringResource(R.string.settings_face_frame),
                    settings.showFaceFrame,
                    actions.onFaceFrame,
                    "toggle-face-frame",
                )
                CardDivider()
                ToggleRow(
                    stringResource(R.string.settings_smile),
                    settings.smileRequired,
                    actions.onSmile,
                    "toggle-smile",
                )
                CardDivider()
                ToggleRow(
                    stringResource(R.string.settings_print_receipt),
                    settings.printDemoReceipt,
                    actions.onPrintReceipt,
                    "toggle-print-receipt",
                )
            }
        }
        if (diagnostics) {
            SettingsCard {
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
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                SettingRow(stringResource(R.string.settings_smile_hold)) {
                    val unit = stringResource(R.string.settings_seconds_short)

                    SegmentedControl(
                        options = SmileCheck.HOLD_SECONDS.toList(),
                        selected = settings.smileHoldSeconds,
                        label = { "$it $unit" },
                        onSelect = actions.onSmileHold,
                        modifier = Modifier.fillMaxWidth().testTag("smile-hold"),
                    )
                }
                SettingRow(stringResource(R.string.settings_payment_flow)) {
                    val labels =
                        mapOf(
                            PaymentFlow.ONE_STEP to stringResource(R.string.flow_one_step),
                            PaymentFlow.TWO_STEP to stringResource(R.string.flow_two_steps),
                        )

                    SegmentedControl(
                        options = PaymentFlow.entries,
                        selected = settings.paymentFlow,
                        label = { labels.getValue(it) },
                        onSelect = actions.onPaymentFlow,
                        modifier = Modifier.fillMaxWidth().testTag("payment-flow"),
                    )
                }
                SettingRow(stringResource(R.string.settings_detector_input)) {
                    SegmentedControl(
                        options = DetectorInput.SIZES,
                        selected = settings.detectorInputSize,
                        label = { it.toString() },
                        onSelect = actions.onDetectorInput,
                        modifier = Modifier.fillMaxWidth().testTag("detector-input"),
                    )
                }
            }
            SecondaryButton(
                text = stringResource(R.string.diag_title),
                onClick = actions.onDiagnostics,
                icon = Icons.Rounded.MonitorHeart,
                trailingIcon = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                modifier = Modifier.fillMaxWidth().testTag("open-diagnostics"),
            )
        }
        if (readiness) {
            SecondaryButton(
                text = stringResource(R.string.ready_title),
                onClick = actions.onReadiness,
                icon = Icons.Rounded.TaskAlt,
                trailingIcon = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                modifier = Modifier.fillMaxWidth().testTag("open-readiness"),
            )
        }
        if (enrollment) {
            SecondaryButton(
                text = stringResource(R.string.enr_title),
                onClick = actions.onEnrollment,
                icon = Icons.Rounded.PersonAddAlt1,
                trailingIcon = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                modifier = Modifier.fillMaxWidth().testTag("open-enrollment"),
            )
        }
        if (practice) {
            SecondaryButton(
                text = stringResource(R.string.practice_title),
                onClick = actions.onPractice,
                icon = Icons.Rounded.CenterFocusStrong,
                trailingIcon = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                modifier = Modifier.fillMaxWidth().testTag("open-practice"),
            )
        }
        PrimaryButton(
            text = stringResource(R.string.settings_done),
            onClick = actions.onDismiss,
            modifier = Modifier.fillMaxWidth().padding(top = 4.dp).testTag("settings-done"),
        )
        Text(
            text = stringResource(R.string.settings_version, versionName),
            style = PosTheme.type.caption,
            color = colors.textTertiary,
            textAlign = TextAlign.Center,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

/** A group of related settings on one glass card. */
@Composable
private fun SettingsCard(
    spacing: Dp = 18.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    GlassPanel(
        modifier = Modifier.fillMaxWidth(),
        shape = PosShapes.Card,
        contentPadding = PaddingValues(horizontal = 18.dp, vertical = if (spacing == 0.dp) 4.dp else 18.dp),
        horizontalAlignment = Alignment.Start,
        verticalArrangement = Arrangement.spacedBy(spacing),
        content = content,
    )
}

@Composable
private fun SettingRow(
    title: String,
    control: @Composable () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(text = title.uppercase(), style = PosTheme.type.label, color = PosTheme.colors.textSecondary)
        control()
    }
}

/** A hairline between the rows of a card, fading out at both ends. */
@Composable
private fun CardDivider() {
    Box(
        Modifier
            .fillMaxWidth()
            .height(1.dp)
            .background(PosTheme.gradients.divider),
    )
}

@Composable
private fun ToggleRow(
    title: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    tag: String,
) {
    val colors = PosTheme.colors

    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 60.dp)
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange)
            .testTag(tag)
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = title,
            style = PosTheme.type.body,
            color = colors.textPrimary,
            modifier = Modifier.weight(1f).padding(end = 12.dp),
        )
        Switch(
            checked = checked,
            onCheckedChange = null,
            colors =
                SwitchDefaults.colors(
                    checkedTrackColor = colors.accentDeep,
                    checkedThumbColor = if (colors.isLight) colors.surfaceStrong else colors.textPrimary,
                    checkedBorderColor = colors.accent.copy(alpha = 0.6f),
                    uncheckedTrackColor = colors.surface,
                    uncheckedThumbColor = colors.textSecondary,
                    uncheckedBorderColor = colors.outlineStrong,
                ),
        )
    }
}
