package com.company.pos.domain

import java.time.ZoneOffset
import java.time.ZonedDateTime
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DemoReceiptTest {
    private val labels =
        ReceiptLabels(
            paymentByFace = "Оплата лицом",
            amount = "Сумма",
            dateTime = "Дата и время",
            operation = "Номер операции",
            demo = "ДЕМО",
            notPaymentDocument = "не платёжный документ",
        )
    private val paymentId = requireNotNull(PaymentId.parseOrNull("9a8b7c6d-1e2f-4a3b-8c4d-5e6f7a8b9c0d"))
    private val receipt =
        DemoReceipt(
            store = "FacePay Demo",
            amount = Money(125_050, Currency.UYU),
            approvedAt = ZonedDateTime.of(2026, 12, 4, 14, 3, 27, 0, ZoneOffset.ofHours(-3)),
            paymentId = paymentId,
        )

    private fun lines(): List<ReceiptLine> =
        DemoReceiptLayout(labels, MoneyFormatter(AppLanguage.RUSSIAN)).lines(receipt)

    @Test
    fun `the receipt names the store, the amount with its currency, the moment and the operation`() {
        val texts = lines().map(ReceiptLine::text)

        assertEquals("FacePay Demo", texts.first())
        assertTrue("Оплата лицом" in texts)
        assertTrue("${MoneyFormatter(AppLanguage.RUSSIAN).format(receipt.amount).full} UYU" in texts)
        assertTrue("2026-12-04 14:03:27 UTC-03:00" in texts)
        assertTrue(paymentId.value in texts)
    }

    @Test
    fun `the demo warning is the largest text, bold and centred`() {
        val demo = lines().single { it.text == "ДЕМО" }
        val warning = lines().single { it.text == "не платёжный документ" }

        assertEquals(ReceiptLine.Size.HUGE, demo.size)
        assertTrue(demo.bold && demo.centered && warning.bold && warning.centered)
        assertEquals(listOf(demo), lines().filter { it.size == ReceiptLine.Size.HUGE })
    }

    @Test
    fun `a receipt has nothing about the customer`() {
        val fields =
            DemoReceipt::class.java.declaredFields
                .map { it.name }
                .filterNot { it.startsWith("$") }

        assertEquals(setOf("store", "amount", "approvedAt", "paymentId"), fields.toSet())
    }

    @Test(expected = IllegalArgumentException::class)
    fun `a receipt without a store name is refused`() {
        receipt.copy(store = " ")
    }
}
