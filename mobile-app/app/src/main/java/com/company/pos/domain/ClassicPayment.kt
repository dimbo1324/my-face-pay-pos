package com.company.pos.domain

import timber.log.Timber

/**
 * The hook behind "pay another way": card, phone or QR belong to the customer's classic
 * acquiring, which the terminal's standard flow runs. The payment adapter plugs in here.
 */
interface ClassicPaymentHook {
    fun onClassicPaymentRequested(amount: Money)
}

/** Until a payment adapter exists the terminal's standard flow takes over by itself. */
class StandardFlowPayment : ClassicPaymentHook {
    override fun onClassicPaymentRequested(amount: Money) {
        Timber.i("classic payment requested: amount=%d %s", amount.minor, amount.currency.code)
    }
}
