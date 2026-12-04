package com.company.pos.data.printer

import com.company.pos.data.network.WallClock
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.ApprovedSaleListener
import com.company.pos.domain.DemoReceipt
import com.company.pos.domain.DemoReceiptLayout
import com.company.pos.domain.Money
import com.company.pos.domain.MoneyFormatter
import com.company.pos.domain.PaymentId
import com.company.pos.domain.ReceiptLabels
import com.company.pos.domain.TerminalSettings
import java.time.ZoneId
import java.time.ZonedDateTime
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import timber.log.Timber

/**
 * Prints the demo receipt of an approved sale when the terminal's settings ask for it (D-55):
 * off by default, and never in a release build. Printing runs in [scope], after the approval is
 * on screen: a missing printer, an empty roll or a failure is logged and changes nothing about
 * the payment. The log names the payment by its short reference only.
 */
class DemoReceiptDesk(
    private val settings: () -> TerminalSettings,
    private val debugBuild: Boolean,
    private val store: String,
    private val labels: (AppLanguage) -> ReceiptLabels,
    private val printer: ReceiptPrinter,
    private val clock: WallClock,
    private val scope: CoroutineScope,
    private val zone: () -> ZoneId = ZoneId::systemDefault,
) : ApprovedSaleListener {
    override fun approved(
        amount: Money,
        paymentId: PaymentId,
    ) {
        val current = settings()

        if (!current.printsDemoReceipt(debugBuild)) {
            Timber.i("demo receipt: not printed, switched off: payment=%s", paymentId.shortReference)

            return
        }

        val receipt = DemoReceipt(store, amount, ZonedDateTime.ofInstant(clock.now(), zone()), paymentId)
        val lines = DemoReceiptLayout(labels(current.language), MoneyFormatter(current.language)).lines(receipt)

        scope.launch {
            val outcome = printer.print(lines)

            Timber.i(
                "demo receipt: payment=%s lines=%d outcome=%s",
                paymentId.shortReference,
                lines.size,
                outcome,
            )
        }
    }
}
