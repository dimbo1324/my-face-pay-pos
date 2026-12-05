package com.company.pos.ui.terminal

import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.company.pos.di.AppContainer
import com.company.pos.ui.diagnostics.DiagnosticsViewModel
import com.company.pos.ui.enrollment.EnrollmentViewModel
import com.company.pos.ui.feedback.FeedbackPlayer
import com.company.pos.ui.feedback.SoundPoolFeedbackPlayer
import com.company.pos.ui.payment.PaymentViewModel
import com.company.pos.ui.practice.PracticeViewModel
import com.company.pos.ui.readiness.ShiftReadinessViewModel
import kotlinx.coroutines.launch

/**
 * Everything the launcher activity does, so `MainActivity` (the app's entry point) stays a few
 * delegating calls: kiosk presentation, sounds, the view models and the Compose tree. View models
 * live in the activity's store, so they survive a configuration change as before.
 */
class TerminalHost(
    private val activity: ComponentActivity,
    private val container: AppContainer,
) {
    private var feedbackPlayer: FeedbackPlayer? = null

    fun start() {
        activity.enableEdgeToEdge()
        enterKioskPresentation()
        activity.lifecycleScope.launch { container.clockMonitor.refresh() }
        // Exchange-rate hint (D-48): keeps the rate table current while the terminal is shown.
        activity.lifecycleScope.launch {
            activity.repeatOnLifecycle(Lifecycle.State.STARTED) { container.exchangeRates.run() }
        }

        val player = SoundPoolFeedbackPlayer(activity, activity.window.decorView)
        val build = TerminalBuild(versionName = container.config.versionName, demo = container.config.isDebug)
        val terminal = terminalViewModel()
        val payment = paymentViewModel()
        val diagnostics = if (build.demo) viewModel<DiagnosticsViewModel> { container.newDiagnostics() } else null
        val enrollment = if (build.demo) viewModel<EnrollmentViewModel> { container.newEnrollment() } else null
        val practice = if (build.demo) viewModel<PracticeViewModel> { container.newPractice() } else null
        val readiness = viewModel<ShiftReadinessViewModel> { container.newShiftReadiness() }

        feedbackPlayer = player
        activity.setContent {
            TerminalRoute(
                terminal = terminal,
                payment = payment,
                build = build,
                feedbackPlayer = player,
                diagnostics = diagnostics,
                enrollment = enrollment,
                practice = practice,
                readiness = readiness,
                exchangeRates = container.exchangeRates.table,
            )
        }
    }

    /** Dialogs and sheets bring the system bars back; hide them again when focus returns. */
    fun onFocusChanged(hasFocus: Boolean) {
        if (hasFocus) {
            enterKioskPresentation()
        }
    }

    fun release() {
        feedbackPlayer?.release()
        feedbackPlayer = null
    }

    private fun terminalViewModel(): TerminalViewModel =
        viewModel {
            TerminalViewModel(container.settingsStore, container.pendingPaymentStore, container.classicPayment)
        }

    private fun paymentViewModel(): PaymentViewModel =
        viewModel {
            PaymentViewModel(
                container.faceProcessor,
                container.identificationRepository,
                container.paymentRepository,
                container.pendingPaymentStore,
                container.wallClock,
                clockMonitor = container.clockMonitor,
                voice = container.newVoicePrompter(),
                receipts = container.demoReceipts,
            )
        }

    private inline fun <reified T : ViewModel> viewModel(crossinline create: () -> T): T =
        ViewModelProvider(activity, viewModelFactory { initializer { create() } })[T::class.java]

    private fun enterKioskPresentation() {
        WindowCompat.getInsetsController(activity.window, activity.window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.systemBars())
        }
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }
}
