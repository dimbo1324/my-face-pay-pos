package com.company.pos.logging

import android.content.Context
import androidx.annotation.VisibleForTesting
import com.company.pos.BuildConfig
import java.io.File
import timber.log.Timber

/**
 * Installs the application's log sinks once per process: Logcat in debug builds and the
 * JSON-lines file sink always, both filtered by the [LogLevel] in `files/log-level`. Code logs
 * through [Timber] only; biometric data, images, embeddings and secrets must never be passed to a
 * log call.
 */
object PosLogging {
    private const val LOG_DIRECTORY = "logs"
    private const val CRASH_FLUSH_TIMEOUT_MS = 250L

    @Volatile
    private var installed = false

    @Volatile
    private var fileTree: JsonFileLogTree? = null

    var level: LogLevel = LogLevel.ALL
        private set

    @Synchronized
    fun install(context: Context) {
        if (installed) {
            return
        }

        installed = true
        level = LogLevel.read(File(context.filesDir, LogLevel.FILE_NAME))

        if (level != LogLevel.OFF) {
            if (BuildConfig.DEBUG) {
                Timber.plant(LevelDebugTree(level))
            }

            val tree = JsonFileLogTree(File(context.filesDir, LOG_DIRECTORY), level = level)
            fileTree = tree
            Timber.plant(tree)
        }

        Thread.setDefaultUncaughtExceptionHandler(
            CrashLogger(Thread.getDefaultUncaughtExceptionHandler()) { fileTree?.flush(CRASH_FLUSH_TIMEOUT_MS) },
        )
        Timber
            .tag(LogTags.LOGGING)
            .i("logging installed: version=%s debug=%s level=%s", BuildConfig.VERSION_NAME, BuildConfig.DEBUG, level.id)
    }

    @VisibleForTesting
    @Synchronized
    internal fun resetForTests() {
        Timber.uprootAll()
        fileTree = null
        installed = false
        level = LogLevel.ALL
    }

    private class LevelDebugTree(
        private val level: LogLevel,
    ) : Timber.DebugTree() {
        override fun isLoggable(
            tag: String?,
            priority: Int,
        ): Boolean = level.admits(tag, priority)
    }

    internal class CrashLogger(
        private val delegate: Thread.UncaughtExceptionHandler?,
        private val flushLogs: () -> Unit,
    ) : Thread.UncaughtExceptionHandler {
        override fun uncaughtException(
            thread: Thread,
            error: Throwable,
        ) {
            Timber.e(error, "uncaught exception on thread %s", thread.name)
            flushLogs()
            delegate?.uncaughtException(thread, error)
        }
    }
}
