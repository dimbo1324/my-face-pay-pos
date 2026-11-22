package com.company.pos.logging

import android.util.Log
import java.io.File
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import org.json.JSONObject
import timber.log.Timber

/**
 * Writes every log event the [level] admits as one JSON line to `files/logs/pos-<UTC date>.jsonl` on the
 * device, keeping the newest [retainedFiles] files; older files are pruned when the first line of
 * a day is written. Writes happen on a single background thread so the camera and UI threads
 * never block on disk I/O.
 *
 * Pull the files with `cargo xtask android-logs`; they land in `out/logs/android/`.
 */
class JsonFileLogTree(
    private val directory: File,
    private val retainedFiles: Int = 7,
    private val today: () -> LocalDate = { LocalDate.now(ZoneOffset.UTC) },
    private val level: LogLevel = LogLevel.ALL,
) : Timber.Tree() {
    private val writer: ExecutorService =
        Executors.newSingleThreadExecutor { runnable ->
            Thread(runnable, "pos-log-writer").apply { isDaemon = true }
        }

    /** The day of the file written last; touched only on the writer thread. */
    private var currentDay: LocalDate? = null

    override fun isLoggable(
        tag: String?,
        priority: Int,
    ): Boolean = level.admits(tag, priority)

    override fun log(
        priority: Int,
        tag: String?,
        message: String,
        t: Throwable?,
    ) {
        // Timber appends the stack trace to the message; it is stored once, under "error".
        val text = if (t == null) message else message.lineSequence().first()
        val line = encode(priority, tag, text, t)

        writer.execute { append(line) }
    }

    private fun encode(
        priority: Int,
        tag: String?,
        message: String,
        throwable: Throwable?,
    ): String =
        JSONObject()
            .put("timestamp", Instant.now().toString())
            .put("level", levelName(priority))
            .put("tag", tag ?: "pos")
            .put("thread", Thread.currentThread().name)
            .put("message", message)
            .apply { throwable?.let { put("error", Log.getStackTraceString(it)) } }
            .toString()

    private fun append(line: String) {
        runCatching {
            val day = today()

            directory.mkdirs()
            File(directory, "pos-$day.jsonl").appendText(line + "\n")

            if (day != currentDay) {
                currentDay = day
                pruneOldFiles()
            }
        }.onFailure { error -> Log.e(TAG, "cannot write log file", error) }
    }

    private fun pruneOldFiles() {
        directory
            .listFiles { file -> file.name.startsWith("pos-") && file.name.endsWith(".jsonl") }
            ?.sortedByDescending(File::getName)
            ?.drop(retainedFiles)
            ?.forEach(File::delete)
    }

    private fun levelName(priority: Int): String =
        when (priority) {
            Log.VERBOSE -> "TRACE"
            Log.DEBUG -> "DEBUG"
            Log.INFO -> "INFO"
            Log.WARN -> "WARN"
            Log.ERROR -> "ERROR"
            else -> "FATAL"
        }

    private companion object {
        const val TAG = "JsonFileLogTree"
    }
}
