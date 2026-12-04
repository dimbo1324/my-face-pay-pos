package com.company.pos.domain

import java.time.ZonedDateTime

/**
 * The paper receipt of an approved sale on the demo account (D-55). It has no field for the
 * customer: no name, no reference to a person, nothing biometric. The operation number is the
 * payment id the gateway issued.
 */
data class DemoReceipt(
    val store: String,
    val amount: Money,
    val approvedAt: ZonedDateTime,
    val paymentId: PaymentId,
) {
    init {
        require(store.isNotBlank()) { "a receipt names the store" }
    }
}

/** The fixed words of the receipt in the terminal's language. */
data class ReceiptLabels(
    val paymentByFace: String,
    val amount: String,
    val dateTime: String,
    val operation: String,
    val demo: String,
    val notPaymentDocument: String,
)

/** One printed line; the printer maps the size to a font. */
data class ReceiptLine(
    val text: String,
    val size: Size = Size.NORMAL,
    val bold: Boolean = false,
    val centered: Boolean = false,
) {
    enum class Size {
        SMALL,
        NORMAL,
        LARGE,
        HUGE,
    }

    companion object {
        val RULE = ReceiptLine("-".repeat(RULE_LENGTH), Size.SMALL)

        private const val RULE_LENGTH = 48
    }
}

/** Lays a [DemoReceipt] out as printed lines; the demo warning is the largest text on it. */
class DemoReceiptLayout(
    private val labels: ReceiptLabels,
    private val money: MoneyFormatter,
) {
    fun lines(receipt: DemoReceipt): List<ReceiptLine> =
        listOf(
            ReceiptLine(receipt.store, ReceiptLine.Size.LARGE, bold = true, centered = true),
            ReceiptLine.RULE,
            ReceiptLine(labels.paymentByFace, bold = true, centered = true),
            ReceiptLine(labels.amount),
            ReceiptLine(amount(receipt.amount), ReceiptLine.Size.LARGE, bold = true),
            ReceiptLine(labels.dateTime),
            ReceiptLine(ReceiptTime.format(receipt.approvedAt)),
            ReceiptLine(labels.operation),
            ReceiptLine(receipt.paymentId.value, ReceiptLine.Size.SMALL),
            ReceiptLine.RULE,
            ReceiptLine(labels.demo, ReceiptLine.Size.HUGE, bold = true, centered = true),
            ReceiptLine(labels.notPaymentDocument, ReceiptLine.Size.LARGE, bold = true, centered = true),
            ReceiptLine.RULE,
        )

    private fun amount(value: Money): String = "${money.format(value).full} ${value.currency.code}"
}
