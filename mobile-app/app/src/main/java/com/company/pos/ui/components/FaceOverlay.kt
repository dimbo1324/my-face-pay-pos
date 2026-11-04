package com.company.pos.ui.components

import android.graphics.RectF
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import com.company.pos.ui.main.BiometricStatus

/**
 * Custom Canvas Overlay for displaying face alignment oval and detection bounding box.
 */
@Composable
fun FaceOverlay(
    modifier: Modifier = Modifier,
    status: BiometricStatus,
    faceBoundingBox: RectF? = null
) {
    val strokeColor = when (status) {
        BiometricStatus.IDLE, BiometricStatus.LOOKING_FOR_FACE -> Color.White.copy(alpha = 0.6f)
        BiometricStatus.FACE_DETECTED, BiometricStatus.VERIFYING_LIVENESS -> Color(0xFF00E5FF) // Cyan
        BiometricStatus.PROCESSING_PAYMENT -> Color(0xFFFFD600) // Yellow
        BiometricStatus.SUCCESS -> Color(0xFF00E676) // Green
        BiometricStatus.FAILED -> Color(0xFFFF1744) // Red
    }

    Canvas(modifier = modifier.fillMaxSize()) {
        val width = size.width
        val height = size.height

        // Central face alignment guide oval
        val ovalWidth = width * 0.65f
        val ovalHeight = height * 0.55f
        val ovalLeft = (width - ovalWidth) / 2f
        val ovalTop = (height - ovalHeight) / 2.4f

        drawOval(
            color = strokeColor,
            topLeft = Offset(ovalLeft, ovalTop),
            size = Size(ovalWidth, ovalHeight),
            style = Stroke(
                width = 8f,
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(20f, 15f), 0f)
            )
        )

        // Bounding box for detected face (if present)
        faceBoundingBox?.let { rect ->
            // Scale bounding box coordinates relative to canvas size
            val scaleX = width / 640f
            val scaleY = height / 480f

            drawRoundRect(
                color = strokeColor,
                topLeft = Offset(rect.left * scaleX, rect.top * scaleY),
                size = Size((rect.right - rect.left) * scaleX, (rect.bottom - rect.top) * scaleY),
                cornerRadius = CornerRadius(16f, 16f),
                style = Stroke(width = 6f)
            )
        }
    }
}
