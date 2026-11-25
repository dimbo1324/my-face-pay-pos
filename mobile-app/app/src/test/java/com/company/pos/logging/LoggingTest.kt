package com.company.pos.logging

import android.content.Context
import android.util.Log
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import java.nio.file.Files
import java.time.LocalDate
import java.util.concurrent.TimeUnit
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import timber.log.Timber

@RunWith(AndroidJUnit4::class)
class JsonFileLogTreeTest {
    init {
        Timber.uprootAll()
    }

    private val directory: File = Files.createTempDirectory("pos-logs").toFile()

    private fun awaitLines(count: Int = 1): List<String> {
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(5)

        while (System.nanoTime() < deadline) {
            val lines = directory.listFiles().orEmpty().flatMap { it.readLines() }

            if (lines.size >= count) {
                return lines
            }

            Thread.sleep(10)
        }

        return emptyList()
    }

    @Test
    fun `writes one JSON object per event with level, tag and error`() {
        val tree = JsonFileLogTree(directory)

        Timber.plant(tree)
        Timber.tag("Checkout").e(IllegalStateException("boom"), "verify failed")
        Timber.uproot(tree)

        val event = JSONObject(awaitLines().single())

        assertEquals("ERROR", event.getString("level"))
        assertEquals("Checkout", event.getString("tag"))
        assertEquals("verify failed", event.getString("message"))
        assertTrue(event.getString("error").contains("boom"))
        assertTrue(event.getString("timestamp").endsWith("Z"))
    }

    @Test
    fun `the important level writes only what it admits`() {
        val tree = JsonFileLogTree(directory, level = LogLevel.IMPORTANT)

        Timber.plant(tree)
        Timber.tag("Checkout").i("dropped")
        Timber.tag("Checkout").w("kept warning")
        Timber.tag(LogTags.PAYMENT_TIMING).i("payment timing: kept")
        Timber.uproot(tree)

        awaitLines(2)
        Thread.sleep(100)

        val messages =
            directory.listFiles().orEmpty().flatMap { it.readLines() }.map {
                JSONObject(
                    it,
                ).getString("message")
            }

        assertEquals(listOf("kept warning", "payment timing: kept"), messages)
    }

    @Test
    fun `maps every priority and prunes old files`() {
        listOf("pos-2020-01-01.jsonl", "pos-2020-01-02.jsonl").forEach { File(directory, it).writeText("{}\n") }

        val tree = JsonFileLogTree(directory, retainedFiles = 1)

        Timber.plant(tree)
        Timber.v("m")
        Timber.d("m")
        Timber.i("m")
        Timber.w("m")
        Timber.wtf("m")
        Timber.uproot(tree)

        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(5)

        while (directory.listFiles().orEmpty().size > 1 && System.nanoTime() < deadline) {
            Thread.sleep(10)
        }

        val levels = awaitLines(count = 5).map { JSONObject(it).getString("level") }

        assertEquals(1, directory.listFiles()!!.size)
        assertTrue(levels.containsAll(listOf("TRACE", "DEBUG", "INFO", "WARN", "FATAL")))
    }

    @Test
    fun `old files are pruned once a day, not on every line`() {
        var day = LocalDate.of(2026, 11, 20)
        val tree = JsonFileLogTree(directory, retainedFiles = 1, today = { day })
        val old = File(directory, "pos-2020-01-01.jsonl")

        Timber.plant(tree)
        Timber.i("first")
        Timber.i("second")
        // The writer runs one task after another: a visible second line means the first line's
        // pruning is over.
        awaitLines(count = 2)
        old.writeText("{}\n")
        Timber.i("third")
        awaitLines(count = 4)

        assertTrue(old.exists())

        day = day.plusDays(1)
        Timber.i("fourth")
        Timber.uproot(tree)

        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(5)

        while (directory.listFiles().orEmpty().size > 1 && System.nanoTime() < deadline) {
            Thread.sleep(10)
        }

        assertEquals(listOf("pos-2026-11-21.jsonl"), directory.listFiles()!!.map(File::getName))
    }

    @Test
    fun `enforces the per-day file size cap and flushes queued events`() {
        val tree = JsonFileLogTree(directory, maxDailyBytes = 120L)

        Timber.plant(tree)
        Timber.i("first line fits under cap")
        Timber.i("second line exceeds cap and is skipped")
        tree.flush()
        Timber.uproot(tree)

        val lines = directory.listFiles().orEmpty().flatMap { it.readLines() }

        assertEquals(1, lines.size)
        assertEquals("first line fits under cap", JSONObject(lines.single()).getString("message"))
    }
}

@RunWith(AndroidJUnit4::class)
class PosLoggingTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val levelFile = File(context.filesDir, LogLevel.FILE_NAME)

    @After
    fun tearDown() {
        levelFile.delete()
        PosLogging.resetForTests()
    }

    @Test
    fun `installs the trees once`() {
        PosLogging.resetForTests()
        levelFile.delete()

        PosLogging.install(context)

        val planted = Timber.treeCount

        PosLogging.install(context)

        assertEquals(planted, Timber.treeCount)
        assertTrue(planted >= 1)
        assertEquals(LogLevel.ALL, PosLogging.level)
    }

    @Test
    fun `the level file switches logging off`() {
        PosLogging.resetForTests()
        context.filesDir.mkdirs()
        levelFile.writeText("off\n")

        PosLogging.install(context)

        assertEquals(LogLevel.OFF, PosLogging.level)
        assertEquals(0, Timber.treeCount)
    }

    @Test
    fun `the level file selects important`() {
        PosLogging.resetForTests()
        context.filesDir.mkdirs()
        levelFile.writeText("important")

        PosLogging.install(context)

        assertEquals(LogLevel.IMPORTANT, PosLogging.level)
        assertTrue(Timber.treeCount >= 1)
    }

    @Test
    fun `crash logger flushes logs before delegating to the uncaught exception handler`() {
        var flushed = false
        var delegated = false
        val logger =
            PosLogging.CrashLogger(
                delegate = Thread.UncaughtExceptionHandler { _, _ -> delegated = true },
                flushLogs = { flushed = true },
            )

        logger.uncaughtException(Thread.currentThread(), IllegalStateException("fatal"))

        assertTrue(flushed)
        assertTrue(delegated)
    }
}

class LogLevelTest {
    @Test
    fun `parses the three names and nothing else`() {
        assertEquals(LogLevel.OFF, LogLevel.parse("off"))
        assertEquals(LogLevel.IMPORTANT, LogLevel.parse(" important\r\n"))
        assertEquals(LogLevel.ALL, LogLevel.parse("all"))
        listOf("", "OFF", "debug", "verbose").forEach { assertNull(LogLevel.parse(it)) }
    }

    @Test
    fun `a missing or wrong file means all`() {
        val directory = Files.createTempDirectory("pos-level").toFile()

        assertEquals(LogLevel.ALL, LogLevel.read(File(directory, "missing")))
        assertEquals(LogLevel.ALL, LogLevel.read(File(directory, "wrong").apply { writeText("loud") }))
        assertEquals(LogLevel.OFF, LogLevel.read(File(directory, "off").apply { writeText("off") }))
    }

    @Test
    fun `important keeps warnings, errors and the report lines`() {
        val level = LogLevel.IMPORTANT

        assertFalse(level.admits("Checkout", Log.INFO))
        assertFalse(level.admits(null, Log.DEBUG))
        assertTrue(level.admits("Checkout", Log.WARN))
        assertTrue(level.admits(null, Log.ERROR))
        assertTrue(level.admits(LogTags.PAYMENT_TIMING, Log.INFO))
        assertTrue(level.admits(LogTags.LOGGING, Log.INFO))
        assertFalse(LogLevel.OFF.admits(LogTags.PAYMENT_TIMING, Log.ERROR))
        assertTrue(LogLevel.ALL.admits(null, Log.VERBOSE))
    }
}
