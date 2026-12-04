package com.company.pos.data.printer

import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.domain.MoneyFormatter
import com.company.pos.domain.PaymentId
import com.company.pos.domain.ReceiptLine
import com.company.pos.domain.TerminalSettings
import com.company.pos.testing.FixedWallClock
import java.time.ZoneOffset
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class DemoReceiptDeskTest {
    private val printed = mutableListOf<List<ReceiptLine>>()
    private val paymentId = requireNotNull(PaymentId.parseOrNull("9a8b7c6d-1e2f-4a3b-8c4d-5e6f7a8b9c0d"))
    private val amount = Money(7_300, Currency.USD)
    private val labels = AndroidReceiptLabels(ApplicationProvider.getApplicationContext())

    private fun desk(
        settings: TerminalSettings,
        debugBuild: Boolean = true,
        outcome: PrintOutcome = PrintOutcome.Sent,
    ): DemoReceiptDesk =
        DemoReceiptDesk(
            settings = { settings },
            debugBuild = debugBuild,
            store = "FacePay Demo",
            labels = labels::labels,
            printer =
                object : ReceiptPrinter {
                    override suspend fun print(lines: List<ReceiptLine>): PrintOutcome {
                        printed += lines

                        return outcome
                    }
                },
            clock = FixedWallClock(),
            scope = CoroutineScope(Dispatchers.Unconfined),
            zone = { ZoneOffset.UTC },
        )

    @Test
    fun `by default nothing is printed`() {
        desk(TerminalSettings()).approved(amount, paymentId)

        assertTrue(printed.isEmpty())
    }

    @Test
    fun `a release build never prints, whatever the stored setting`() {
        desk(TerminalSettings(printDemoReceipt = true), debugBuild = false).approved(amount, paymentId)

        assertTrue(printed.isEmpty())
    }

    @Test
    fun `a debug build with printing on prints the receipt in the terminal's language`() {
        desk(TerminalSettings(printDemoReceipt = true, language = AppLanguage.RUSSIAN)).approved(amount, paymentId)

        val texts = printed.single().map(ReceiptLine::text)

        assertEquals("FacePay Demo", texts.first())
        assertTrue("Оплата лицом" in texts && "ДЕМО" in texts && "не платёжный документ" in texts)
        assertTrue("${MoneyFormatter(AppLanguage.RUSSIAN).format(amount).full} USD" in texts)
        assertTrue("2027-01-15 08:00:00 UTC" in texts)
    }

    @Test
    fun `a printer without paper changes nothing for the caller`() {
        desk(TerminalSettings(printDemoReceipt = true), outcome = PrintOutcome.OutOfPaper).approved(amount, paymentId)

        assertEquals(1, printed.size)
    }

    @Test
    fun `the words come in every language of the terminal`() {
        assertEquals("Pago con rostro", labels.labels(AppLanguage.SPANISH_UY).paymentByFace)
        assertEquals("not a payment document", labels.labels(AppLanguage.ENGLISH).notPaymentDocument)
    }
}
