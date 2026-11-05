package com.company.pos.ui.payment.components

import android.media.AudioManager
import android.media.ToneGenerator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import com.company.pos.ui.payment.PaymentUiState

/** Короткий сигнал успеха и более длинный сигнал отказа. Не рисует ничего. */
@Composable
fun PhaseFeedback(phase: PaymentUiState.Phase) {
    val tone = remember { ToneGenerator(AudioManager.STREAM_NOTIFICATION, 70) }
    DisposableEffect(Unit) {
        onDispose { tone.release() }
    }
    LaunchedEffect(phase) {
        when (phase) {
            is PaymentUiState.Phase.Success -> tone.startTone(ToneGenerator.TONE_PROP_ACK, 200)
            is PaymentUiState.Phase.Failure -> tone.startTone(ToneGenerator.TONE_PROP_NACK, 400)
            else -> Unit
        }
    }
}
