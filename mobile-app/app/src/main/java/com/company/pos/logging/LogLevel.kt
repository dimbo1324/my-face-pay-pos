package com.company.pos.logging

import android.util.Log
import java.io.File

/**
 * How much the app logs, set by the file `files/log-level` on the device (`cargo xtask log-level`
 * writes it in a debug build). Read once when the app starts; without the file everything is
 * logged, as before the switch existed.
 */
enum class LogLevel(
    val id: String,
) {
    /** No log lines, neither in Logcat nor in the files. */
    OFF("off"),

    /** Warnings, errors and the lines reports depend on (tags in [IMPORTANT_TAGS]). */
    IMPORTANT("important"),

    /** Every line. */
    ALL("all"),
    ;

    fun admits(
        tag: String?,
        priority: Int,
    ): Boolean =
        when (this) {
            OFF -> false
            IMPORTANT -> priority >= Log.WARN || tag in IMPORTANT_TAGS
            ALL -> true
        }

    companion object {
        const val FILE_NAME = "log-level"

        /** The `PaymentTiming` line feeds `cargo xtask demo-timing`; the start line names the level. */
        val IMPORTANT_TAGS = setOf(LogTags.PAYMENT_TIMING, LogTags.LOGGING)

        fun parse(text: String): LogLevel? = entries.firstOrNull { it.id == text.trim() }

        /** The level in [file]; [ALL] when it is missing, unreadable or names no level. */
        fun read(file: File): LogLevel = runCatching { parse(file.readText()) }.getOrNull() ?: ALL
    }
}

/** Timber tags other code and the log tools depend on. */
object LogTags {
    const val PAYMENT_TIMING = "PaymentTiming"
    const val LOGGING = "PosLogging"
}
