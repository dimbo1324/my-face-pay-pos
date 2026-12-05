package com.company.pos.ui.terminal

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import com.company.pos.fx.ExchangeRateTable
import com.company.pos.ui.components.CameraPreview
import com.company.pos.ui.diagnostics.DiagnosticsViewModel
import com.company.pos.ui.enrollment.EnrollmentViewModel
import com.company.pos.ui.feedback.FeedbackPlayer
import com.company.pos.ui.payment.PaymentViewModel
import com.company.pos.ui.practice.PracticeViewModel
import com.company.pos.ui.readiness.ShiftReadinessViewModel
import kotlinx.coroutines.flow.StateFlow
import timber.log.Timber

/** Binds [TerminalApp] to the real camera and the runtime camera permission. */
@Composable
fun TerminalRoute(
    terminal: TerminalViewModel,
    payment: PaymentViewModel,
    build: TerminalBuild,
    feedbackPlayer: FeedbackPlayer,
    diagnostics: DiagnosticsViewModel? = null,
    enrollment: EnrollmentViewModel? = null,
    practice: PracticeViewModel? = null,
    readiness: ShiftReadinessViewModel? = null,
    exchangeRates: StateFlow<ExchangeRateTable?>? = null,
) {
    val context = LocalContext.current
    var granted by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED,
        )
    }
    val launcher =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { result ->
            Timber.i("camera permission granted=%s", result)
            granted = result
        }

    LaunchedEffect(Unit) {
        if (!granted) {
            launcher.launch(Manifest.permission.CAMERA)
        }
    }

    TerminalApp(
        terminal = terminal,
        payment = payment,
        build = build,
        feedbackPlayer = feedbackPlayer,
        cameraGranted = granted,
        onRequestCamera = { launcher.launch(Manifest.permission.CAMERA) },
        diagnostics = diagnostics,
        enrollment = enrollment,
        practice = practice,
        readiness = readiness,
        exchangeRates = exchangeRates,
        camera = { lens, onFrame -> CameraPreview(lens = lens, onFrameAvailable = onFrame) },
    )
}
