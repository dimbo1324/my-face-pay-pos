package com.company.pos.ui.payment

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import com.company.pos.BuildConfig
import com.company.pos.ui.payment.components.DebugFaceBox
import com.company.pos.ui.payment.components.DemoBadge
import com.company.pos.ui.payment.components.PaymentFaceMask
import com.company.pos.ui.payment.components.PaymentHeader
import com.company.pos.ui.payment.components.PaymentStatus
import com.company.pos.ui.payment.components.PhaseFeedback
import com.company.pos.ui.payment.components.ScreenZones
import com.company.pos.ui.payment.components.SuccessReceipt
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme

/** Чистый экран: получает состояние и камеру, ничего не решает сам. */
@Composable
fun PaymentScreen(
    state: PaymentUiState,
    showDebugFace: Boolean,
    onServiceRequested: () -> Unit,
    modifier: Modifier = Modifier,
    camera: @Composable () -> Unit,
) {
    val phase = state.phase
    PhaseFeedback(phase)
    Box(modifier.fillMaxSize().background(PosTheme.colors.background)) {
        camera()
        PaymentFaceMask(phase)

        if (showDebugFace) {
            state.face?.let { DebugFaceBox(it) }
        }

        Column(Modifier.fillMaxSize()) {
            PaymentHeader(
                amount = state.amount,
                onServiceRequested = onServiceRequested,
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .weight(ScreenZones.HEADER)
                        .statusBarsPadding(),
            )
            Spacer(Modifier.weight(ScreenZones.CAMERA))
            PaymentStatus(
                phase = phase,
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .weight(ScreenZones.HINT),
            )
        }

        AnimatedVisibility(
            visible = phase is PaymentUiState.Phase.Success,
            enter = fadeIn(tween(PosMotion.LONG)),
            exit = ExitTransition.None,
        ) {
            if (phase is PaymentUiState.Phase.Success) {
                SuccessReceipt(amount = state.amount, success = phase)
            }
        }

        if (BuildConfig.DEMO_MODE) {
            DemoBadge(
                Modifier
                    .align(Alignment.BottomEnd)
                    .navigationBarsPadding()
                    .padding(PosTheme.spacing.s),
            )
        }
    }
}
