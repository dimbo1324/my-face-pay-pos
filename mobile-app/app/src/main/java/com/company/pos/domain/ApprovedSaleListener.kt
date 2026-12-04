package com.company.pos.domain

/** Told once for every approved sale the customer was shown; must return at once and never throw. */
fun interface ApprovedSaleListener {
    fun approved(
        amount: Money,
        paymentId: PaymentId,
    )

    companion object {
        val NONE = ApprovedSaleListener { _, _ -> }
    }
}
