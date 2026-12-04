package com.company.pos.data.printer

import com.company.pos.domain.ReceiptLine

/** What became of one receipt sent to the printer. */
sealed interface PrintOutcome {
    /** The printer reported itself ready and took the receipt. */
    data object Sent : PrintOutcome

    /** This device has no printer this app knows how to drive (an emulator, a phone). */
    data object NoPrinter : PrintOutcome

    data object OutOfPaper : PrintOutcome

    /** The printer refused or failed; [status] is its own code when it gave one. */
    data class Failed(
        val status: Int?,
    ) : PrintOutcome
}

/** Prints receipt lines; never throws, every failure is a [PrintOutcome]. */
interface ReceiptPrinter {
    suspend fun print(lines: List<ReceiptLine>): PrintOutcome
}
