package com.company.pos.ui.components

import android.graphics.RectF
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import com.company.pos.ui.main.BiometricStatus

object FintechColors {
    val CyberCyan = Color(0xFF00E5FF)
    val Emerald = Color(0xFF00C853)
    val NeonRed = Color(0xFFFF1744)
    val WarningYellow = Color(0xFFFFD600)
    val IdleWhite = Color(0xFFFFFFFF).copy(alpha = 0.3f)
}

@Composable
fun FaceOverlay(
    modifier: Modifier = Modifier,
    status: BiometricStatus,
    faceBoundingBox: RectF? = null
) {
    val targetColor = when (status) {
        BiometricStatus.IDLE, BiometricStatus.LOOKING_FOR_FACE -> FintechColors.IdleWhite
        BiometricStatus.FACE_DETECTED, BiometricStatus.VERIFYING_LIVENESS -> FintechColors.CyberCyan
        BiometricStatus.PROCESSING_PAYMENT -> FintechColors.WarningYellow
        BiometricStatus.SUCCESS -> FintechColors.Emerald
        BiometricStatus.FAILED -> FintechColors.NeonRed
    }

    // Плавный переход цвета при изменении статуса
    val strokeColor by animateColorAsState(
        targetValue = targetColor,
        animationSpec = tween(durationMillis = 800),
        label = "strokeColor"
    )

    val infiniteTransition = rememberInfiniteTransition(label = "pulse")

    // Пульсация прозрачности для сканирующих состояний
    val pulseAlpha by infiniteTransition.animateFloat(
        initialValue = 0.15f,
        targetValue = 0.6f,
        animationSpec = infiniteRepeatable(
            animation = tween(1200, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse
        ),
        label = "pulseAlpha"
    )

    // Анимация лазера
    val scanLinePosition by infiniteTransition.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1500, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse
        ),
        label = "scanLine"
    )

    val isScanning = status == BiometricStatus.FACE_DETECTED || status == BiometricStatus.VERIFYING_LIVENESS || status == BiometricStatus.PROCESSING_PAYMENT

    Canvas(modifier = modifier.fillMaxSize()) {
        val width = size.width
        val height = size.height

        // Изящный, тонкий направляющий овал
        val ovalWidth = width * 0.65f
        val ovalHeight = height * 0.55f
        val ovalLeft = (width - ovalWidth) / 2f
        val ovalTop = (height - ovalHeight) / 2.4f
        val ovalRect = Rect(ovalLeft, ovalTop, ovalLeft + ovalWidth, ovalTop + ovalHeight)

        // Мягкое пульсирующее внешнее свечение
        drawOval(
            color = strokeColor.copy(alpha = if (isScanning) pulseAlpha else 0.1f),
            topLeft = Offset(ovalLeft - 2f, ovalTop - 2f),
            size = Size(ovalWidth + 4f, ovalHeight + 4f),
            style = Stroke(width = 16f)
        )

        // Тонкий внутренний пунктирный контур
        drawOval(
            color = strokeColor,
            topLeft = Offset(ovalLeft, ovalTop),
            size = Size(ovalWidth, ovalHeight),
            style = Stroke(
                width = 3f,
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(40f, 20f), 0f)
            )
        )

        // Плавная анимация лазерного луча
        if (isScanning) {
            clipPath(Path().apply { addOval(ovalRect) }) {
                val scanY = ovalTop + (ovalHeight * scanLinePosition)
                
                // Градиентное "тело" лазера
                drawRect(
                    brush = Brush.verticalGradient(
                        colors = listOf(Color.Transparent, strokeColor.copy(alpha = 0.5f), Color.Transparent),
                        startY = scanY - 80f,
                        endY = scanY + 80f
                    ),
                    topLeft = Offset(ovalLeft, scanY - 80f),
                    size = Size(ovalWidth, 160f)
                )
                
                // Яркая сердцевина лазера
                drawLine(
                    color = strokeColor,
                    start = Offset(ovalLeft, scanY),
                    end = Offset(ovalLeft + ovalWidth, scanY),
                    strokeWidth = 4f
                )
            }
        }

        // Футуристичная рамка обнаруженного лица (светящиеся уголки)
        faceBoundingBox?.let { rect ->
            val scaleX = width / 640f
            val scaleY = height / 480f

            val boxLeft = rect.left * scaleX
            val boxTop = rect.top * scaleY
            val boxWidth = (rect.right - rect.left) * scaleX
            val boxHeight = (rect.bottom - rect.top) * scaleY

            val cornerLength = boxWidth * 0.15f
            val strokeW = 4f

            val cornerPath = Path().apply {
                // Top-left
                moveTo(boxLeft, boxTop + cornerLength)
                lineTo(boxLeft, boxTop)
                lineTo(boxLeft + cornerLength, boxTop)
                // Top-right
                moveTo(boxLeft + boxWidth - cornerLength, boxTop)
                lineTo(boxLeft + boxWidth, boxTop)
                lineTo(boxLeft + boxWidth, boxTop + cornerLength)
                // Bottom-right
                moveTo(boxLeft + boxWidth, boxTop + boxHeight - cornerLength)
                lineTo(boxLeft + boxWidth, boxTop + boxHeight)
                lineTo(boxLeft + boxWidth - cornerLength, boxTop + boxHeight)
                // Bottom-left
                moveTo(boxLeft + cornerLength, boxTop + boxHeight)
                lineTo(boxLeft, boxTop + boxHeight)
                lineTo(boxLeft, boxTop + boxHeight - cornerLength)
            }

            // Основной контур рамки
            drawPath(
                path = cornerPath,
                color = strokeColor,
                style = Stroke(width = strokeW, cap = StrokeCap.Round)
            )
            
            // Мягкое пульсирующее свечение рамки
            drawPath(
                path = cornerPath,
                color = strokeColor.copy(alpha = pulseAlpha),
                style = Stroke(width = strokeW * 3, cap = StrokeCap.Round)
            )
        }
    }
}
