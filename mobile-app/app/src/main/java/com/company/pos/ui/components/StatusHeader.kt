package com.company.pos.ui.components

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.company.pos.ui.main.BiometricStatus

@Composable
fun StatusHeader(
    modifier: Modifier = Modifier,
    paymentAmount: String,
    status: BiometricStatus,
    customerName: String? = null,
    maskedAccount: String? = null,
    errorMessage: String? = null
) {
    val statusText = when (status) {
        BiometricStatus.IDLE, BiometricStatus.LOOKING_FOR_FACE -> "Посмотрите в камеру"
        BiometricStatus.FACE_DETECTED -> "Лицо обнаружено"
        BiometricStatus.VERIFYING_LIVENESS -> "Проверка подлинности (Liveness)..."
        BiometricStatus.PROCESSING_PAYMENT -> "Отправка биометрии на бэкенд Qdrant..."
        BiometricStatus.SUCCESS -> if (customerName != null) "Здравствуйте, $customerName!" else "Оплата прошла успешно!"
        BiometricStatus.FAILED -> errorMessage ?: "Ошибка распознавания"
    }

    val backgroundColor = when (status) {
        BiometricStatus.SUCCESS -> Color(0xFF1B5E20)
        BiometricStatus.FAILED -> Color(0xFFB71C1C)
        else -> Color(0xFF1E1E2E).copy(alpha = 0.9f)
    }

    Card(
        modifier = modifier.fillMaxWidth().padding(16.dp),
        shape = RoundedCornerShape(20.dp),
        colors = CardDefaults.cardColors(containerColor = backgroundColor),
        elevation = CardDefaults.cardElevation(defaultElevation = 8.dp)
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(20.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Text(
                text = "К оплате: $paymentAmount",
                color = Color.White,
                fontSize = 28.sp,
                fontWeight = FontWeight.Bold
            )

            Spacer(modifier = Modifier.height(8.dp))

            Text(
                text = statusText,
                color = Color(0xFFFFD54F),
                fontSize = 20.sp,
                fontWeight = FontWeight.Medium,
                textAlign = TextAlign.Center
            )

            if (status == BiometricStatus.SUCCESS && maskedAccount != null) {
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = "Карта: $maskedAccount | Чек отправлен",
                    color = Color.LightGray,
                    fontSize = 14.sp
                )
            }
        }
    }
}
