package com.company.pos.ui.terminal

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PhotoCamera
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.ui.designsystem.AuroraBackground
import com.company.pos.ui.designsystem.PrimaryButton
import com.company.pos.ui.theme.PosTheme

/** Explains why the camera is needed before asking for it. */
@Composable
fun PermissionScreen(
    onRequest: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = PosTheme.colors
    val pulse = rememberInfiniteTransition(label = "permissionPulse")
    val scale by pulse.animateFloat(
        1f,
        1.08f,
        infiniteRepeatable(tween(1_400, easing = FastOutSlowInEasing), RepeatMode.Reverse),
        label = "scale",
    )

    AuroraBackground(modifier.testTag("screen-permission")) {
        Column(
            Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .padding(32.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(
                Modifier
                    .size(112.dp)
                    .graphicsLayer {
                        scaleX = scale
                        scaleY = scale
                    }.clip(CircleShape)
                    .background(
                        Brush.radialGradient(
                            listOf(colors.accent.copy(alpha = 0.35f), colors.accentDeep.copy(alpha = 0.08f)),
                        ),
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    Icons.Rounded.PhotoCamera,
                    contentDescription = null,
                    tint = colors.textPrimary,
                    modifier = Modifier.size(48.dp),
                )
            }
            Spacer(Modifier.height(28.dp))
            Text(
                text = stringResource(R.string.permission_title),
                style = PosTheme.type.headline,
                color = colors.textPrimary,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(12.dp))
            Text(
                text = stringResource(R.string.permission_body),
                style = PosTheme.type.body,
                color = colors.textSecondary,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(36.dp))
            PrimaryButton(
                text = stringResource(R.string.permission_button),
                onClick = onRequest,
                modifier = Modifier.fillMaxWidth().testTag("permission-allow"),
            )
        }
    }
}
