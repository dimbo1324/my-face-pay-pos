package com.company.pos.ui.payment

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.Currency
import com.company.pos.domain.DeclineReason
import com.company.pos.domain.Money
import com.company.pos.domain.PaymentId
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.MainDispatcherRule
import com.company.pos.ui.payment.PaymentUiState.Phase
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(AndroidJUnit4::class)
class PaymentReceiptTest {
    @get:Rule
    val main = MainDispatcherRule()

    private val fixture = PaymentViewModelTestFixture()

    @Test
    fun `an approval on screen asks once for its receipt, with the amount and the payment id`() =
        runTest(main.dispatcher) {
            with(fixture) {
                startCheckout()
                runCurrent()

                assertTrue(viewModel.state.value.phase is Phase.Success)
                assertEquals(listOf(amount to paymentId), receipts)
            }
        }

    @Test
    fun `a decline or an unconfirmed sale prints nothing`() =
        runTest(main.dispatcher) {
            for (outcome in listOf(SaleOutcome.Declined(DeclineReason.INSUFFICIENT_FUNDS), SaleOutcome.NotConfirmed)) {
                val run = PaymentViewModelTestFixture()

                run.payments.sale = outcome
                run.startCheckout()
                runCurrent()

                assertTrue(run.viewModel.state.value.phase is Phase.Failure)
                assertEquals(emptyList<Pair<Money, PaymentId>>(), run.receipts)
            }
        }

    @Test
    fun `a resumed sale that turns out approved gets its receipt`() =
        runTest(main.dispatcher) {
            with(fixture) {
                val request = SaleRequest("sale-earlier", "identification-earlier", Money(7_300, Currency.USD))
                val earlier = PendingPayment(request, FixedWallClock.START_EPOCH_SECOND - 60L)

                pendingStore.save(earlier)
                viewModel.resume(earlier, mirrored = true)
                runCurrent()

                assertEquals(listOf(request.amount to paymentId), receipts)
            }
        }
}
