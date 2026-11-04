package com.company.pos.ui.components

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.company.pos.ui.main.BiometricStatus

private val CardGlass = Color(0xFF0F141E).copy(alpha = 0.75f)
private val CyberCyan = Color(0xFF00E5FF)
private val Emerald = Color(0xFF00C853)
private val NeonRed = Color(0xFFFF1744)
private val WarningYellow = Color(0xFFFFD600)
private val TextPrimary = Color(0xFFFFFFFF)
private val TextSecondary = Color(0xFFA0AABF)

@Composable
fun StatusHeader(
    modifier: Modifier = Modifier,
    paymentAmount: String,
    status: BiometricStatus,
    customerName: String? = null,
    maskedAccount: String? = null,
    errorMessage: String? = null
) {
    val targetColor = when (status) {
        BiometricStatus.IDLE, BiometricStatus.LOOKING_FOR_FACE -> TextSecondary
        BiometricStatus.FACE_DETECTED, BiometricStatus.VERIFYING_LIVENESS -> CyberCyan
        BiometricStatus.PROCESSING_PAYMENT -> WarningYellow
        BiometricStatus.SUCCESS -> Emerald
        BiometricStatus.FAILED -> NeonRed
    }

    val statusColor by animateColorAsState(
        targetValue = targetColor,
        animationSpec = tween(800), label = "color"
    )

    // Динамический градиент карточки: в случае успеха добавляем приятный изумрудный оттенок на фон
    val backgroundBrush = if (status == BiometricStatus.SUCCESS) {
        Brush.verticalGradient(
            colors = listOf(Emerald.copy(alpha = 0.15f), CardGlass)
        )
    } else {
        Brush.verticalGradient(
            colors = listOf(Color.White.copy(alpha = 0.05f), CardGlass)
        )
    }

    Card(
        modifier = modifier
            .fillMaxWidth()
            .padding(24.dp),
        shape = RoundedCornerShape(28.dp),
        colors = CardDefaults.cardColors(containerColor = Color.Transparent),
        border = BorderStroke(1.dp, statusColor.copy(alpha = 0.4f)),
        elevation = CardDefaults.cardElevation(defaultElevation = 24.dp)
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(backgroundBrush)
                .padding(vertical = 32.dp, horizontal = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Text(
                text = "К ОПЛАТЕ",
                color = TextSecondary,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = 3.sp
            )
            
            Spacer(modifier = Modifier.height(8.dp))
            
            Text(
                text = paymentAmount,
                color = TextPrimary,
                fontSize = 48.sp,
                fontWeight = FontWeight.ExtraBold,
                fontFamily = FontFamily.Monospace,
                letterSpacing = 1.sp
            )

            Spacer(modifier = Modifier.height(24.dp))

            AnimatedContent(
                targetState = status,
                transitionSpec = {
                    fadeIn(tween(500)) togetherWith fadeOut(tween(500))
                }, label = "status_content"
            ) { targetStatus ->
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    // Анимированная иконка для финальных статусов
                    when (targetStatus) {
                        BiometricStatus.SUCCESS -> {
                            Icon(
                                imageVector = Icons.Rounded.CheckCircle,
                                contentDescription = "Success",
                                tint = statusColor,
                                modifier = Modifier.size(48.dp)
                            )
                            Spacer(modifier = Modifier.height(12.dp))
                        }
                        BiometricStatus.FAILED -> {
                            Icon(
                                imageVector = Icons.Rounded.ErrorOutline,
                                contentDescription = "Error",
                                tint = statusColor,
                                modifier = Modifier.size(48.dp)
                            )
                            Spacer(modifier = Modifier.height(12.dp))
                        }
                        else -> {
                            // Оставляем пустым для промежуточных состояний, чтобы не перегружать интерфейс
                        }
                    }

                    val currentStatusText = when (targetStatus) {
                        BiometricStatus.IDLE, BiometricStatus.LOOKING_FOR_FACE -> "ПОСМОТРИТЕ В КАМЕРУ"
                        BiometricStatus.FACE_DETECTED -> "ЛИЦО ОБНАРУЖЕНО"
                        BiometricStatus.VERIFYING_LIVENESS -> "ПРОВЕРКА LIVENESS..."
                        BiometricStatus.PROCESSING_PAYMENT -> "ОБРАБОТКА ДАННЫХ..."
                        BiometricStatus.SUCCESS -> if (customerName != null) "ЗДРАВСТВУЙТЕ, ${customerName.uppercase()}!" else "ОПЛАТА УСПЕШНА"
                        BiometricStatus.FAILED -> errorMessage?.uppercase() ?: "ОШИБКА РАСПОЗНАВАНИЯ"
                    }

                    Text(
                        text = currentStatusText,
                        color = statusColor,
                        fontSize = if (targetStatus == BiometricStatus.SUCCESS) 20.sp else 16.sp,
                        fontWeight = FontWeight.Bold,
                        textAlign = TextAlign.Center,
                        letterSpacing = 1.5.sp
                    )

                    if (targetStatus == BiometricStatus.SUCCESS && maskedAccount != null) {
                        Spacer(modifier = Modifier.height(8.dp))
                        Text(
                            text = "КАРТА: $maskedAccount • ЧЕК ОТПРАВЛЕН",
                            color = TextPrimary.copy(alpha = 0.7f),
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                            letterSpacing = 1.sp
                        )
                    }
                }
            }
        }
    }
}
