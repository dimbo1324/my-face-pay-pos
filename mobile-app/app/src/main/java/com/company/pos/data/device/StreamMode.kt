package com.company.pos.data.device

/** How many camera output streams a lens is asked for. */
enum class StreamMode {
    TWO_STREAMS,
    SINGLE_STREAM,
}

enum class StreamModeReason {
    DEFAULT,
    REMEMBERED,
    STALL,
}

class StreamDecision(
    val mode: StreamMode,
    val reason: StreamModeReason,
)

/**
 * Decides between a preview plus analysis and analysis alone. Some camera HALs without an ISP
 * stall when two streams run; such a lens is remembered and starts with one stream from then on.
 * The one-stream mode is final for a session: there is nothing below it to fall back to, so a
 * stall there is never answered with another switch.
 */
class StreamModePolicy {
    fun initial(remembered: Boolean): StreamDecision =
        if (remembered) {
            StreamDecision(StreamMode.SINGLE_STREAM, StreamModeReason.REMEMBERED)
        } else {
            StreamDecision(StreamMode.TWO_STREAMS, StreamModeReason.DEFAULT)
        }

    /** The decision after a stall or a camera error in [current], or null when nothing can change. */
    fun onStall(current: StreamMode): StreamDecision? =
        when (current) {
            StreamMode.TWO_STREAMS -> StreamDecision(StreamMode.SINGLE_STREAM, StreamModeReason.STALL)
            StreamMode.SINGLE_STREAM -> null
        }
}
