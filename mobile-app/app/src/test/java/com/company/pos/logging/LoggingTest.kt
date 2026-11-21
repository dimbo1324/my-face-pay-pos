package com.company.pos.logging

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.File
import java.nio.file.Files
import java.time.LocalDate
import java.util.concurrent.TimeUnit
import org.json.JSONObject
import org.junit.Assert.assertEquals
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
}

@RunWith(AndroidJUnit4::class)
class PosLoggingTest {
    @Test
    fun `installs the trees once`() {
        Timber.uprootAll()

        val context = ApplicationProvider.getApplicationContext<Context>()

        PosLogging.install(context)

        val planted = Timber.treeCount

        PosLogging.install(context)

        assertEquals(planted, Timber.treeCount)
        assertTrue(planted >= 1)
        Timber.uprootAll()
    }
}
