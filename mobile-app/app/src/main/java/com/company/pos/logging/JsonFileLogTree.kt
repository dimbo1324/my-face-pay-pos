package com.company.pos.logging

import android.util.Log
import java.io.File
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ExecutorService
import java.util.concurrent.ThreadFactory
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import org.json.JSONObject
import timber.log.Timber

/**
 * Writes every log event the [level] admits as one JSON line to `files/logs/pos-<UTC date>.jsonl` on the
 * device, keeping the newest [retainedFiles] files and capping each daily file at [maxDailyBytes]; older
 * files are pruned when the first line of a day is written. Writes happen on a single background thread
 * backed by a bounded queue so the camera and UI threads never block on disk I/O.
 *
 * Pull the files with `cargo xtask android-logs`; they land in `out/logs/android/`.
 */
class JsonFileLogTree(
    private val directory: File,
    private val retainedFiles: Int = DEFAULT_RETAINED_FILES,
    private val today: () -> LocalDate = { LocalDate.now(ZoneOffset.UTC) },
    private val level: LogLevel = LogLevel.ALL,
    private val maxDailyBytes: Long = MAX_DAILY_LOG_BYTES,
) : Timber.Tree() {
    private val writer: ExecutorService =
        ThreadPoolExecutor(
            WRITER_CORE_POOL_SIZE,
            WRITER_MAX_POOL_SIZE,
            WRITER_KEEP_ALIVE_MS,
            TimeUnit.MILLISECONDS,
            ArrayBlockingQueue(MAX_LOG_QUEUE_SIZE),
            ThreadFactory { runnable ->
                Thread(runnable, WRITER_THREAD_NAME).apply { isDaemon = true }
            },
            ThreadPoolExecutor.DiscardOldestPolicy(),
        )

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

    /** Waits up to [timeoutMs] for already-queued log lines to reach disk. */
    internal fun flush(timeoutMs: Long = FLUSH_TIMEOUT_MS) {
        runCatching {
            writer.submit {}.get(timeoutMs, TimeUnit.MILLISECONDS)
        }
    }

    private fun encode(
        priority: Int,
        tag: String?,
        message: String,
        throwable: Throwable?,
    ): String =
        JSONObject()
            .put(KEY_TIMESTAMP, Instant.now().toString())
            .put(KEY_LEVEL, levelName(priority))
            .put(KEY_TAG, tag ?: DEFAULT_TAG)
            .put(KEY_THREAD, Thread.currentThread().name)
            .put(KEY_MESSAGE, message)
            .apply { throwable?.let { put(KEY_ERROR, Log.getStackTraceString(it)) } }
            .toString()

    private fun append(line: String) {
        runCatching {
            val day = today()

            directory.mkdirs()

            val file = File(directory, "$FILE_PREFIX$day$FILE_SUFFIX")

            if (file.length() < maxDailyBytes) {
                file.appendText(line + "\n")
            }

            if (day != currentDay) {
                currentDay = day
                pruneOldFiles()
            }
        }.onFailure { error -> Log.e(TAG, "cannot write log file", error) }
    }

    private fun pruneOldFiles() {
        directory
            .listFiles { file -> file.name.startsWith(FILE_PREFIX) && file.name.endsWith(FILE_SUFFIX) }
            ?.sortedByDescending(File::getName)
            ?.drop(retainedFiles)
            ?.forEach(File::delete)
    }

    private fun levelName(priority: Int): String =
        when (priority) {
            Log.VERBOSE -> LEVEL_TRACE
            Log.DEBUG -> LEVEL_DEBUG
            Log.INFO -> LEVEL_INFO
            Log.WARN -> LEVEL_WARN
            Log.ERROR -> LEVEL_ERROR
            else -> LEVEL_FATAL
        }

    companion object {
        const val DEFAULT_RETAINED_FILES = 7
        const val MAX_DAILY_LOG_BYTES = 10L * 1024L * 1024L
        const val MAX_LOG_QUEUE_SIZE = 512
        const val FLUSH_TIMEOUT_MS = 250L

        private const val TAG = "JsonFileLogTree"
        private const val WRITER_CORE_POOL_SIZE = 1
        private const val WRITER_MAX_POOL_SIZE = 1
        private const val WRITER_KEEP_ALIVE_MS = 0L
        private const val WRITER_THREAD_NAME = "pos-log-writer"
        private const val DEFAULT_TAG = "pos"
        private const val FILE_PREFIX = "pos-"
        private const val FILE_SUFFIX = ".jsonl"
        private const val KEY_TIMESTAMP = "timestamp"
        private const val KEY_LEVEL = "level"
        private const val KEY_TAG = "tag"
        private const val KEY_THREAD = "thread"
        private const val KEY_MESSAGE = "message"
        private const val KEY_ERROR = "error"
        private const val LEVEL_TRACE = "TRACE"
        private const val LEVEL_DEBUG = "DEBUG"
        private const val LEVEL_INFO = "INFO"
        private const val LEVEL_WARN = "WARN"
        private const val LEVEL_ERROR = "ERROR"
        private const val LEVEL_FATAL = "FATAL"
    }
}
