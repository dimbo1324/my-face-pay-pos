@file:Suppress("ktlint:standard:filename")

package com.company.pos.ui.payment

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.compose.ui.tooling.preview.PreviewParameterProvider
import com.company.pos.domain.Money
import com.company.pos.ui.theme.PosTheme

class PaymentStateProvider : PreviewParameterProvider<PaymentUiState> {
    private val amount = Money(9_999_000)
    override val values =
        sequenceOf(
            PaymentUiState(amount, PaymentUiState.Phase.WaitingForFace),
            PaymentUiState(amount, PaymentUiState.Phase.Aligning(FaceHint.MoveCloser)),
            PaymentUiState(amount, PaymentUiState.Phase.Aligning(null)),
            PaymentUiState(amount, PaymentUiState.Phase.Processing),
            PaymentUiState(amount, PaymentUiState.Phase.Success("Константин", "•• 0034")),
            PaymentUiState(amount, PaymentUiState.Phase.Failure(FailureReason.InsufficientFunds)),
            PaymentUiState(amount, PaymentUiState.Phase.Failure(FailureReason.NoConnection)),
        )
}

@Preview(widthDp = 360, heightDp = 720)
@Preview(widthDp = 360, heightDp = 720, fontScale = 1.3f)
@Preview(widthDp = 411, heightDp = 891)
@Composable
private fun PaymentScreenPreview(
    @PreviewParameter(PaymentStateProvider::class) state: PaymentUiState,
) {
    PosTheme {
        PaymentScreen(
            state = state,
            showDebugFace = false,
            onServiceRequested = {},
            camera = { Box(Modifier.fillMaxSize().background(Color.DarkGray)) },
        )
    }
}
