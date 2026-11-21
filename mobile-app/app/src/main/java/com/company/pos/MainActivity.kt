package com.company.pos

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.company.pos.ui.diagnostics.DiagnosticsViewModel
import com.company.pos.ui.enrollment.EnrollmentViewModel
import com.company.pos.ui.feedback.FeedbackPlayer
import com.company.pos.ui.feedback.SoundPoolFeedbackPlayer
import com.company.pos.ui.payment.PaymentViewModel
import com.company.pos.ui.terminal.TerminalBuild
import com.company.pos.ui.terminal.TerminalRoute
import com.company.pos.ui.terminal.TerminalViewModel
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val container by lazy { (application as PosApplication).container }

    private val terminalViewModel: TerminalViewModel by viewModels {
        viewModelFactory {
            initializer {
                TerminalViewModel(container.settingsStore, container.pendingPaymentStore, container.classicPayment)
            }
        }
    }

    private val paymentViewModel: PaymentViewModel by viewModels {
        viewModelFactory {
            initializer {
                PaymentViewModel(
                    container.faceProcessor,
                    container.identificationRepository,
                    container.paymentRepository,
                    container.pendingPaymentStore,
                    container.wallClock,
                    clockMonitor = container.clockMonitor,
                    voice = container.newVoicePrompter(),
                )
            }
        }
    }

    private val diagnosticsViewModel: DiagnosticsViewModel by viewModels {
        viewModelFactory { initializer { container.newDiagnostics() } }
    }

    private val enrollmentViewModel: EnrollmentViewModel by viewModels {
        viewModelFactory { initializer { container.newEnrollment() } }
    }

    private lateinit var feedbackPlayer: FeedbackPlayer

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        enterKioskPresentation()
        feedbackPlayer = SoundPoolFeedbackPlayer(this, window.decorView)
        lifecycleScope.launch { container.clockMonitor.refresh() }

        val build = TerminalBuild(versionName = container.config.versionName, demo = container.config.isDebug)

        setContent {
            TerminalRoute(
                terminal = terminalViewModel,
                payment = paymentViewModel,
                build = build,
                feedbackPlayer = feedbackPlayer,
                diagnostics = if (build.demo) diagnosticsViewModel else null,
                enrollment = if (build.demo) enrollmentViewModel else null,
            )
        }
    }

    /** Dialogs and sheets bring the system bars back; hide them again when focus returns. */
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)

        if (hasFocus) {
            enterKioskPresentation()
        }
    }

    override fun onDestroy() {
        feedbackPlayer.release()
        super.onDestroy()
    }

    private fun enterKioskPresentation() {
        WindowCompat.getInsetsController(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.systemBars())
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }
}
