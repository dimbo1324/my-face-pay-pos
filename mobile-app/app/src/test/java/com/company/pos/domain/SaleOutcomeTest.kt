package com.company.pos.domain

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PaymentIdTest {
    private val canonical = "9a8b7c6d-1e2f-4a3b-8c4d-5e6f7a8b9c0d"

    @Test
    fun `a canonical uuid is accepted and shortened to its first eight characters`() {
        val id = PaymentId.parseOrNull(canonical)

        assertEquals(canonical, id?.value)
        assertEquals(canonical, id.toString())
        assertEquals("9a8b7c6d", id?.shortReference)
    }

    @Test
    fun `an upper case uuid is normalised to lower case`() {
        assertEquals(PaymentId.parseOrNull(canonical), PaymentId.parseOrNull(canonical.uppercase()))
        assertEquals(canonical, PaymentId.parseOrNull(canonical.uppercase())?.value)
    }

    @Test
    fun `anything that is not a canonical uuid is refused`() {
        listOf(
            null,
            "",
            "  ",
            "payment-1",
            canonical.replace("-", ""),
            canonical.dropLast(1),
            canonical + "0",
            canonical + "\n",
            " $canonical",
            canonical.replaceFirst('9', 'g'),
            "{$canonical}",
        ).forEach { raw -> assertNull("accepted: $raw", PaymentId.parseOrNull(raw)) }
    }
}

class SaleRequestTest {
    private val amount = Money(125_050, Currency.UYU)

    @Test
    fun `a sale keeps its idempotency key apart from the identification id`() {
        val sale = SaleRequest("sale-1", "identification-1", amount)

        assertEquals("sale-1", sale.requestId)
        assertEquals("identification-1", sale.identificationRequestId)
        assertEquals(amount, sale.amount)
        assertNotEquals(sale.requestId, sale.identificationRequestId)
    }

    @Test(expected = IllegalArgumentException::class)
    fun `a sale for nothing is rejected`() {
        SaleRequest("sale-1", "identification-1", Money.zero(Currency.UYU))
    }
}

class SaleOutcomeTest {
    private val paymentId = requireNotNull(PaymentId.parseOrNull("9a8b7c6d-1e2f-4a3b-8c4d-5e6f7a8b9c0d"))

    @Test
    fun `outcomes compare by value and approval is a distinct variant`() {
        assertEquals(SaleOutcome.Approved(paymentId), SaleOutcome.Approved(paymentId))
        assertEquals(
            SaleOutcome.Declined(DeclineReason.LIMIT_EXCEEDED),
            SaleOutcome.Declined(DeclineReason.LIMIT_EXCEEDED),
        )
        assertNotEquals(SaleOutcome.Declined(DeclineReason.LIMIT_EXCEEDED), SaleOutcome.NotConfirmed)
        assertNotEquals(SaleOutcome.NotConfirmed, SaleOutcome.Approved(paymentId))
        assertNotEquals(VoidOutcome.Voided, VoidOutcome.NotConfirmed)
        assertEquals(6, DeclineReason.entries.size)
    }
}
