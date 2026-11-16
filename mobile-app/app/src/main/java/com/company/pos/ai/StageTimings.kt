package com.company.pos.ai

/** The steps of one camera frame whose duration is measured on the terminal. */
enum class Stage(
    val label: String,
) {
    CONVERT("convert"),
    DETECT("detect"),
    BEST_SHOT("best_shot"),
    LIVENESS("liveness"),
}

/** Durations of one [Stage] over the last frames, in milliseconds. */
data class StageStats(
    val count: Int,
    val averageMs: Float,
    val maxMs: Float,
    val lastMs: Float,
)

/**
 * How long each step of the pipeline takes on the real device, over the last [window] frames.
 * Nothing about the person is recorded, only durations, so it can be logged and shown on the
 * diagnostics screen. The budget of the project (detection within 100 ms on a Cortex-A53) can
 * only be checked against these numbers.
 */
class StageTimings(
    private val window: Int = DEFAULT_WINDOW,
    private val nanoTime: () -> Long = System::nanoTime,
) {
    init {
        require(window > 0) { "The window must hold at least one frame" }
    }

    private val samples = Stage.entries.associateWith { LongArray(window) }
    private val counts = Stage.entries.associateWith { 0 }.toMutableMap()
    private val lock = Any()

    fun <T> measure(
        stage: Stage,
        block: () -> T,
    ): T {
        val started = nanoTime()

        try {
            return block()
        } finally {
            record(stage, nanoTime() - started)
        }
    }

    fun record(
        stage: Stage,
        nanos: Long,
    ) {
        synchronized(lock) {
            val count = counts.getValue(stage)

            samples.getValue(stage)[count % window] = nanos.coerceAtLeast(0)
            counts[stage] = count + 1
        }
    }

    /** Statistics of every step that has been measured at least once. */
    fun snapshot(): Map<Stage, StageStats> =
        synchronized(lock) {
            Stage.entries
                .filter { counts.getValue(it) > 0 }
                .associateWith { stage ->
                    val total = counts.getValue(stage)
                    val held = minOf(total, window)
                    val values = samples.getValue(stage)
                    val used = (0 until held).map { values[it] }

                    StageStats(
                        count = total,
                        averageMs = used.average().toFloat() / NANOS_PER_MILLI,
                        maxMs = used.max().toFloat() / NANOS_PER_MILLI,
                        lastMs = values[(total - 1) % window].toFloat() / NANOS_PER_MILLI,
                    )
                }
        }

    /** One line for the log, for example `convert avg=8.1 max=12.0 detect avg=95.3 max=140.2`. */
    fun summary(): String =
        snapshot().entries.joinToString(" ") { (stage, stats) ->
            "%s avg=%.1f max=%.1f".format(java.util.Locale.ROOT, stage.label, stats.averageMs, stats.maxMs)
        }

    companion object {
        const val DEFAULT_WINDOW = 30
        private const val NANOS_PER_MILLI = 1_000_000f
    }
}
