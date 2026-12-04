package com.company.pos.data.printer

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.ReceiptLine
import com.pos.device.printer.Printer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class NewPosReceiptPrinterTest {
    private lateinit var device: Printer
    private val printer = NewPosReceiptPrinter(dispatcher = Dispatchers.Unconfined)
    private val lines =
        listOf(
            ReceiptLine("Store", ReceiptLine.Size.LARGE, bold = true, centered = true),
            ReceiptLine("Amount"),
            ReceiptLine("DEMO", ReceiptLine.Size.HUGE, bold = true, centered = true),
        )

    @Before
    fun setUp() {
        device = Printer.reset()
    }

    @Test
    fun `a ready printer takes the receipt as the customer's app hands it over`() =
        runBlocking {
            assertEquals(PrintOutcome.Sent, printer.print(lines))

            val task = device.started.single()
            val page = requireNotNull(task.canvas)

            assertEquals(130, task.gray)
            assertEquals(listOf("Store", "Amount", "DEMO"), page.texts.map(String::trim))
            assertTrue(page.texts[0].startsWith(" ") && !page.texts[1].startsWith(" "))
            assertEquals(listOf(30f, 22f, 48f), page.sizes)
        }

    @Test
    fun `an empty roll and any other status print nothing`() =
        runBlocking {
            device.status = Printer.PRINTER_STATUS_PAPER_LACK

            assertEquals(PrintOutcome.OutOfPaper, printer.print(lines))

            device.status = 7

            assertEquals(PrintOutcome.Failed(7), printer.print(lines))
            assertTrue(device.started.isEmpty())
        }

    @Test
    fun `a refusal inside the SDK is a failure, not a crash`() =
        runBlocking {
            device.refusal = IllegalStateException("busy")

            assertEquals(PrintOutcome.Failed(null), printer.print(lines))
        }

    @Test
    fun `a device without the NEWPOS SDK has no printer`() =
        runBlocking {
            val elsewhere =
                NewPosReceiptPrinter(classLoader = object : ClassLoader(null) {}, dispatcher = Dispatchers.Unconfined)

            assertEquals(PrintOutcome.NoPrinter, elsewhere.print(lines))
        }

    @Test
    fun `a line too wide for the paper is wrapped at spaces`() =
        runBlocking {
            val narrow = NewPosReceiptPrinter(paperWidthPx = 10f, dispatcher = Dispatchers.Unconfined)

            narrow.print(listOf(ReceiptLine("not a payment document", ReceiptLine.Size.LARGE)))

            val texts = requireNotNull(device.started.single().canvas).texts

            assertTrue(texts.size > 1)
            assertEquals("not a payment document", texts.joinToString(" "))
        }
}
