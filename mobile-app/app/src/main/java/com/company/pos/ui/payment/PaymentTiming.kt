package com.company.pos.ui.payment

import com.company.pos.ai.CameraWatchdog

/**
 * How long results stay on screen before the terminal moves on by itself. An approved sale
 * stays for [successHoldMs], which is also how long the cashier can still void it; a result
 * that needs the cashier's verification never closes by itself.
 */
data class PaymentTiming(
    val successHoldMs: Long = DEFAULT_SUCCESS_HOLD_MS,
    val failureTimeoutMs: Long = DEFAULT_FAILURE_TIMEOUT_MS,
    /** How long an identified customer has to smile; well inside the gateway's 120 s decision window. */
    val smileTimeoutMs: Long = DEFAULT_SMILE_TIMEOUT_MS,
    /** How long the camera may deliver only blank frames before the checkout gives up on it. */
    val cameraBlankTimeoutMs: Long = DEFAULT_CAMERA_BLANK_TIMEOUT_MS,
) {
    companion object {
        const val DEFAULT_SUCCESS_HOLD_MS = 10_000L
        const val DEFAULT_FAILURE_TIMEOUT_MS = 6_000L
        const val DEFAULT_SMILE_TIMEOUT_MS = 10_000L
        const val DEFAULT_CAMERA_BLANK_TIMEOUT_MS = CameraWatchdog.DEFAULT_BLANK_TIMEOUT_MS
    }
}
