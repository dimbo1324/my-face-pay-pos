package com.company.pos.domain

import java.time.ZonedDateTime
import java.util.Locale

/** A receipt's date and time, on screen and on paper: seconds and the zone are always shown. */
object ReceiptTime {
    fun format(moment: ZonedDateTime): String {
        val offset = moment.offset.totalSeconds
        val zone =
            if (offset == 0) {
                "UTC"
            } else {
                val sign = if (offset < 0) '-' else '+'
                val minutes = kotlin.math.abs(offset) / SECONDS_PER_MINUTE

                "UTC%c%02d:%02d".format(Locale.ROOT, sign, minutes / MINUTES_PER_HOUR, minutes % MINUTES_PER_HOUR)
            }

        return "%04d-%02d-%02d %02d:%02d:%02d %s".format(
            Locale.ROOT,
            moment.year,
            moment.monthValue,
            moment.dayOfMonth,
            moment.hour,
            moment.minute,
            moment.second,
            zone,
        )
    }

    private const val SECONDS_PER_MINUTE = 60
    private const val MINUTES_PER_HOUR = 60
}
