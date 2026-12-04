package com.company.pos.ai.smile

import androidx.compose.runtime.Immutable

/**
 * How close the customer's smile is to confirming the payment, for the progress ring. Both values
 * are fractions from 0 to 1: [level] is how far the mouth has widened towards the threshold on the
 * last frame, [hold] how much of the hold time it has already stayed above the threshold. Only
 * relative numbers, like [SmileSummary]: nothing here describes the face itself.
 */
@Immutable
data class SmileMeter(
    val level: Float,
    val hold: Float,
) {
    init {
        require(level in 0f..1f && hold in 0f..1f) { "smile meter values are fractions from 0 to 1" }
    }

    companion object {
        val NONE = SmileMeter(level = 0f, hold = 0f)
        val CONFIRMED = SmileMeter(level = 1f, hold = 1f)
    }
}
