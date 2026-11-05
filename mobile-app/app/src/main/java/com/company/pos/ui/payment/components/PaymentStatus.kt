package com.company.pos.ui.payment.components

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import com.company.pos.ui.payment.PaymentUiState
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme

/** Нижняя зона: заголовок и пояснение текущего состояния. Высота зоны не зависит от текста. */
@Composable
fun PaymentStatus(
    phase: PaymentUiState.Phase,
    modifier: Modifier = Modifier,
) {
    val text = phase.statusText()
    Box(
        modifier.padding(horizontal = PosTheme.spacing.l),
        contentAlignment = Alignment.Center,
    ) {
        AnimatedContent(
            targetState = text,
            transitionSpec = {
                fadeIn(tween(PosMotion.MEDIUM)) togetherWith fadeOut(tween(PosMotion.SHORT))
            },
            label = "status",
        ) { t ->
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(
                    text = t.title,
                    style = PosTheme.type.title,
                    color = t.color,
                    textAlign = TextAlign.Center,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (t.subtitle != null) {
                    Spacer(Modifier.height(PosTheme.spacing.xs))
                    Text(
                        text = t.subtitle,
                        style = PosTheme.type.body,
                        color = PosTheme.colors.textSecondary,
                        textAlign = TextAlign.Center,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}
