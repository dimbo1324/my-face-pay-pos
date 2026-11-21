package com.company.pos.domain

import android.os.SystemClock

/**
 * A clock for durations: milliseconds since an arbitrary origin, never moved by the user, the
 * network or a time zone. Meaningless as a date; only differences between two readings count.
 */
fun interface MonotonicClock {
    fun elapsedMillis(): Long
}

/** Time since boot, sleep included ([SystemClock.elapsedRealtime]). */
class SystemMonotonicClock : MonotonicClock {
    override fun elapsedMillis(): Long = SystemClock.elapsedRealtime()
}
