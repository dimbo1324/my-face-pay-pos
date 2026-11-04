package com.company.pos.ui.main

import android.graphics.RectF
import com.company.pos.ai.model.LivenessStatus

enum class BiometricStatus {
    IDLE,
    LOOKING_FOR_FACE,
    FACE_DETECTED,
    VERIFYING_LIVENESS,
    PROCESSING_PAYMENT,
    SUCCESS,
    FAILED
}

data class MainPosUiState(
    val isCameraPermissionGranted: Boolean = false,
    val status: BiometricStatus = BiometricStatus.IDLE,
    val livenessStatus: LivenessStatus = LivenessStatus.IDLE,
    val faceBoundingBox: RectF? = null,
    val paymentAmount: String = "350.00 ₽",
    val customerName: String? = null,
    val maskedAccount: String? = null,
    val errorMessage: String? = null,
    val processedFrameCount: Long = 0L
)
