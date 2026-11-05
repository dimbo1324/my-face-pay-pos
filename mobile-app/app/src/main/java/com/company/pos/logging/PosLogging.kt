package com.company.pos.logging

import android.content.Context
import com.company.pos.BuildConfig
import java.io.File
import timber.log.Timber

/**
 * Installs the application's log sinks once per process: Logcat in debug builds and the
 * JSON-lines file sink always. Code logs through [Timber] only; biometric data, images,
 * embeddings and secrets must never be passed to a log call.
 */
object PosLogging {
    private const val LOG_DIRECTORY = "logs"

    fun install(context: Context) {
        if (Timber.treeCount > 0) {
            return
        }

        if (BuildConfig.DEBUG) {
            Timber.plant(Timber.DebugTree())
        }

        Timber.plant(JsonFileLogTree(File(context.filesDir, LOG_DIRECTORY)))
        Thread.setDefaultUncaughtExceptionHandler(CrashLogger(Thread.getDefaultUncaughtExceptionHandler()))
        Timber.i("logging installed: version=%s debug=%s", BuildConfig.VERSION_NAME, BuildConfig.DEBUG)
    }

    private class CrashLogger(
        private val delegate: Thread.UncaughtExceptionHandler?,
    ) : Thread.UncaughtExceptionHandler {
        override fun uncaughtException(
            thread: Thread,
            error: Throwable,
        ) {
            Timber.e(error, "uncaught exception on thread %s", thread.name)
            delegate?.uncaughtException(thread, error)
        }
    }
}
