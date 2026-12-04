package com.company.pos.ai

import java.util.EnumMap

/** What one analysed frame cost: only sizes and durations, nothing about the picture's content. */
data class FrameReport(
    val width: Int,
    val height: Int,
    val stageNanos: Map<Stage, Long>,
    val totalNanos: Long,
    val outcome: String,
)

/**
 * Collects the step durations of one frame for its [FrameReport] and feeds the same numbers to
 * the rolling [StageTimings]. Created when the frame's analysis starts, used by one thread.
 */
class FrameTrace(
    private val timings: StageTimings,
    private val nanoTime: () -> Long = System::nanoTime,
) {
    private val started = nanoTime()
    private val stageNanos = EnumMap<Stage, Long>(Stage::class.java)

    fun <T> measure(
        stage: Stage,
        block: () -> T,
    ): T {
        val stageStarted = nanoTime()

        try {
            return block()
        } finally {
            val elapsed = (nanoTime() - stageStarted).coerceAtLeast(0)

            stageNanos[stage] = (stageNanos[stage] ?: 0L) + elapsed
            timings.record(stage, elapsed)
        }
    }

    fun finish(
        width: Int,
        height: Int,
        outcome: String,
    ): FrameReport =
        FrameReport(
            width = width,
            height = height,
            stageNanos = stageNanos.toMap(),
            totalNanos = (nanoTime() - started).coerceAtLeast(0),
            outcome = outcome,
        )
}
