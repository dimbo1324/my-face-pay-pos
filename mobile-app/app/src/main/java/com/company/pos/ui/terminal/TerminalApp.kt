package com.company.pos.ui.terminal

import androidx.camera.core.ImageProxy
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.company.pos.domain.CameraLens
import com.company.pos.fx.ExchangeHintLine
import com.company.pos.fx.ExchangeRateTable
import com.company.pos.ui.designsystem.ClampedFontScale
import com.company.pos.ui.diagnostics.DiagnosticsActions
import com.company.pos.ui.diagnostics.DiagnosticsScreen
import com.company.pos.ui.diagnostics.DiagnosticsViewModel
import com.company.pos.ui.enrollment.EnrollmentActions
import com.company.pos.ui.enrollment.EnrollmentScreen
import com.company.pos.ui.enrollment.EnrollmentViewModel
import com.company.pos.ui.entry.AmountEntryScreen
import com.company.pos.ui.feedback.FeedbackPlayer
import com.company.pos.ui.feedback.LocalFeedback
import com.company.pos.ui.feedback.SilentFeedbackPlayer
import com.company.pos.ui.localization.LocalizedContent
import com.company.pos.ui.payment.CheckoutOptions
import com.company.pos.ui.payment.PaymentEvent
import com.company.pos.ui.payment.PaymentScreen
import com.company.pos.ui.payment.PaymentTiming
import com.company.pos.ui.payment.PaymentViewModel
import com.company.pos.ui.payment.components.ResultActions
import com.company.pos.ui.practice.PracticeScreen
import com.company.pos.ui.practice.PracticeViewModel
import com.company.pos.ui.readiness.ReadinessActions
import com.company.pos.ui.readiness.ShiftReadinessScreen
import com.company.pos.ui.readiness.ShiftReadinessViewModel
import com.company.pos.ui.settings.SettingsActions
import com.company.pos.ui.settings.SettingsSheet
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** Build facts the UI needs to show. */
data class TerminalBuild(
    val versionName: String,
    val demo: Boolean,
    val timing: PaymentTiming = PaymentTiming(),
)

/**
 * The whole terminal UI: language, theme, feedback, camera permission, the amount screen,
 * the checkout and the settings sheet. The camera is a slot so tests can replace it.
 */
@Composable
fun TerminalApp(
    terminal: TerminalViewModel,
    payment: PaymentViewModel,
    build: TerminalBuild,
    feedbackPlayer: FeedbackPlayer,
    cameraGranted: Boolean,
    onRequestCamera: () -> Unit,
    diagnostics: DiagnosticsViewModel? = null,
    enrollment: EnrollmentViewModel? = null,
    readiness: ShiftReadinessViewModel? = null,
    practice: PracticeViewModel? = null,
    exchangeRates: StateFlow<ExchangeRateTable?>? = null,
    camera: @Composable (CameraLens, (ImageProxy) -> Unit) -> Unit,
) {
    val state by terminal.state.collectAsState()
    val checkout by payment.state.collectAsState()
    var settingsOpen by remember { mutableStateOf(false) }
    var diagnosticsOpen by remember { mutableStateOf(false) }
    var enrollmentOpen by remember { mutableStateOf(false) }
    var practiceOpen by remember { mutableStateOf(false) }
    var readinessOpen by remember { mutableStateOf(false) }
    val settings = state.settings
    val rates by (exchangeRates ?: NO_EXCHANGE_RATES).collectAsState()

    LaunchedEffect(payment, settings.voicePrompt, settings.language) {
        payment.setVoicePrompt(settings.voicePrompt, settings.language)
    }

    LaunchedEffect(payment) {
        payment.events.collect { event ->
            when (event) {
                is PaymentEvent.Closed -> terminal.onCheckoutClosed(event.paid)
                PaymentEvent.ClassicPaymentRequested -> terminal.onPayAnotherWay()
            }
        }
    }

    LocalizedContent(settings.language) {
        PosTheme(settings.themeMode, settings.accent) {
            ClampedFontScale {
                CompositionLocalProvider(
                    LocalFeedback provides if (settings.soundEnabled) feedbackPlayer else SilentFeedbackPlayer,
                ) {
                    if (!cameraGranted) {
                        PermissionScreen(onRequest = onRequestCamera)
                    } else {
                        AnimatedContent(
                            targetState = state.screen,
                            transitionSpec = { screenTransition() },
                            label = "screen",
                        ) { screen ->
                            when (screen) {
                                TerminalScreen.AmountEntry -> {
                                    AmountEntryScreen(
                                        state = state,
                                        onKey = terminal::onKey,
                                        onCurrencySelected = terminal::selectCurrency,
                                        onSettingsRequested = { settingsOpen = true },
                                        onCharge = terminal::charge,
                                        // Exchange-rate hint (D-48).
                                        belowAmount = {
                                            if (settings.showExchangeHint) {
                                                ExchangeHintLine(rates, state.amount, settings.language)
                                            }
                                        },
                                    )
                                }

                                is TerminalScreen.Checkout -> {
                                    LaunchedEffect(screen) {
                                        val unresolved = screen.resuming
                                        val mirrored = settings.cameraLens.mirrorsPreview

                                        if (unresolved == null) {
                                            payment.begin(
                                                screen.amount,
                                                mirrored,
                                                settings.smileCheck(build.demo),
                                                settings.paymentFlow(build.demo),
                                            )
                                        } else {
                                            payment.resume(unresolved, mirrored)
                                        }
                                    }

                                    PaymentScreen(
                                        state = checkout,
                                        amount = screen.amount,
                                        options =
                                            CheckoutOptions(
                                                settings.language,
                                                settings.showFaceFrame,
                                                build.demo,
                                                build.timing.successHoldMs,
                                                build.timing.failureTimeoutMs,
                                            ),
                                        actions =
                                            ResultActions(
                                                payment::retry,
                                                payment::cancel,
                                                payment::completeSale,
                                                payment::payAnotherWay,
                                                payment::voidPayment,
                                            ),
                                        onLanguageSelected = terminal::selectLanguage,
                                        camera = { camera(settings.cameraLens, payment::onFrame) },
                                    )
                                }

                                is TerminalScreen.ClassicPayment -> {
                                    ClassicPaymentScreen(
                                        amount = screen.amount,
                                        language = settings.language,
                                        onBack = terminal::onClassicPaymentDismissed,
                                    )
                                }
                            }
                        }

                        if (diagnosticsOpen && diagnostics != null) {
                            val diagnosticsState by diagnostics.state.collectAsState()

                            Dialog(
                                onDismissRequest = { diagnosticsOpen = false },
                                properties = DialogProperties(usePlatformDefaultWidth = false),
                            ) {
                                // A dialog gets the platform context again, so the chosen language
                                // is applied once more inside it.
                                LocalizedContent(settings.language) {
                                    DiagnosticsScreen(
                                        state = diagnosticsState,
                                        actions =
                                            DiagnosticsActions(
                                                onRefresh = diagnostics::refresh,
                                                onClose = { diagnosticsOpen = false },
                                                onRequestReset = diagnostics::requestReset,
                                                onConfirmReset = diagnostics::confirmReset,
                                                onCancelReset = diagnostics::cancelReset,
                                            ),
                                        modifier = Modifier.fillMaxSize(),
                                    )
                                }
                            }
                        }

                        if (readinessOpen && readiness != null) {
                            val readinessState by readiness.state.collectAsState()

                            Dialog(
                                onDismissRequest = { readinessOpen = false },
                                properties = DialogProperties(usePlatformDefaultWidth = false),
                            ) {
                                // A dialog gets the platform context again, so the chosen language
                                // is applied once more inside it.
                                LocalizedContent(settings.language) {
                                    ShiftReadinessScreen(
                                        state = readinessState,
                                        actions =
                                            ReadinessActions(
                                                onRun = readiness::run,
                                                onClose = { readinessOpen = false },
                                            ),
                                        modifier = Modifier.fillMaxSize(),
                                    )
                                }
                            }
                        }

                        if (enrollmentOpen && enrollment != null) {
                            val enrollmentPhase by enrollment.state.collectAsState()
                            val closeEnrollment = {
                                enrollment.close()
                                enrollmentOpen = false
                            }

                            Dialog(
                                onDismissRequest = closeEnrollment,
                                properties = DialogProperties(usePlatformDefaultWidth = false),
                            ) {
                                // A dialog gets the platform context again, so the chosen language
                                // is applied once more inside it.
                                LocalizedContent(settings.language) {
                                    EnrollmentScreen(
                                        phase = enrollmentPhase,
                                        consentVersion = enrollment.consentVersion,
                                        actions =
                                            EnrollmentActions(
                                                onConfirmConsent = enrollment::confirmConsent,
                                                onResend = enrollment::resend,
                                                onStartOver = enrollment::startOver,
                                                onClose = closeEnrollment,
                                            ),
                                        camera = { camera(settings.cameraLens, enrollment::onFrame) },
                                        modifier = Modifier.fillMaxSize(),
                                    )
                                }
                            }
                        }

                        if (practiceOpen && practice != null) {
                            val practiceState by practice.state.collectAsState()
                            val closePractice = {
                                practice.stop()
                                practiceOpen = false
                            }

                            Dialog(
                                onDismissRequest = closePractice,
                                properties = DialogProperties(usePlatformDefaultWidth = false),
                            ) {
                                LocalizedContent(settings.language) {
                                    PracticeScreen(
                                        state = practiceState,
                                        onServerCheck = practice::setServerCheck,
                                        onClose = closePractice,
                                        camera = { camera(settings.cameraLens, practice::onFrame) },
                                        modifier = Modifier.fillMaxSize(),
                                    )
                                }
                            }
                        }

                        if (settingsOpen) {
                            SettingsSheet(
                                settings = settings,
                                versionName = build.versionName,
                                diagnostics = build.demo,
                                enrollment = build.demo && enrollment != null,
                                practice = build.demo && practice != null,
                                readiness = readiness != null,
                                actions =
                                    SettingsActions(
                                        onLanguage = terminal::selectLanguage,
                                        onCurrency = terminal::selectCurrency,
                                        onSound = terminal::setSoundEnabled,
                                        onCameraLens = terminal::selectCameraLens,
                                        onFaceFrame = terminal::setFaceFrameVisible,
                                        onDismiss = { settingsOpen = false },
                                        onSmile = terminal::setSmileRequired,
                                        onSmileSensitivity = terminal::selectSmileSensitivity,
                                        onSmileHold = terminal::selectSmileHoldSeconds,
                                        onPaymentFlow = terminal::selectPaymentFlow,
                                        onDetectorInput = terminal::selectDetectorInputSize,
                                        onPrintReceipt = terminal::setPrintDemoReceipt,
                                        onDiagnostics = {
                                            settingsOpen = false
                                            diagnosticsOpen = true
                                            diagnostics?.refresh()
                                        },
                                        onEnrollment = {
                                            settingsOpen = false
                                            enrollmentOpen = true
                                        },
                                        onPractice = {
                                            settingsOpen = false
                                            practice?.start(
                                                settings.cameraLens.mirrorsPreview,
                                                settings.smileCheck(build.demo),
                                            )
                                            practiceOpen = true
                                        },
                                        onReadiness = {
                                            settingsOpen = false
                                            readinessOpen = true
                                            readiness?.run()
                                        },
                                        onVoice = terminal::setVoicePrompt,
                                        onExchangeHint = terminal::setExchangeHint,
                                        onThemeMode = terminal::selectThemeMode,
                                        onAccent = terminal::selectAccent,
                                    ),
                            )
                        }
                    }
                }
            }
        }
    }
}

private fun screenTransition(): ContentTransform =
    (
        fadeIn(tween(PosMotion.MEDIUM)) +
            scaleIn(tween(PosMotion.LONG, easing = PosMotion.Emphasized), initialScale = 0.97f)
    ).togetherWith(fadeOut(tween(PosMotion.SHORT)) + scaleOut(targetScale = 1.02f))

/** The rate table of a terminal built without one (previews, tests). */
private val NO_EXCHANGE_RATES: StateFlow<ExchangeRateTable?> = MutableStateFlow(null)
