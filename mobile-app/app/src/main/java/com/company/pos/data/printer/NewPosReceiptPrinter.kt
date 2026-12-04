package com.company.pos.data.printer

import android.graphics.Paint
import android.graphics.Typeface
import com.company.pos.domain.ReceiptLine
import java.lang.reflect.Method
import java.lang.reflect.Proxy
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import timber.log.Timber

/**
 * Prints on the NEWPOS thermal printer through the terminal's own system SDK
 * (`com.pos.device.printer`), which the terminal firmware provides at run time as the shared
 * library `com.pos.device`; the manifest asks for it with `uses-library` (not required, so other
 * devices still install the app) and only then the app class loader can see it. The customer's
 * app compiles against the vendor's `sdk.jar` without shipping it; that jar is closed, has no
 * licence and is not in this repository (D-55), so the classes are looked up by name and called
 * exactly as the customer's app calls them: `Printer.getInstance()`, `getStatus()` against
 * `PRINTER_OK` and `PRINTER_STATUS_PAPER_LACK`, `PrintCanvas.drawText(String, Paint)`,
 * `PrintTask.setGray(int)` and `setPrintCanvas`, then `Printer.startPrint(task, listener)`. A
 * device without these classes (an emulator, a phone) gets [PrintOutcome.NoPrinter].
 *
 * The listener's arguments are not documented anywhere we have; the integers it passes are only
 * logged, and [PrintOutcome.Sent] means the printer was ready and took the task.
 */
class NewPosReceiptPrinter(
    private val classLoader: ClassLoader? = NewPosReceiptPrinter::class.java.classLoader,
    private val paperWidthPx: Float = PAPER_WIDTH_PX,
    private val dispatcher: CoroutineDispatcher = Dispatchers.IO,
) : ReceiptPrinter {
    override suspend fun print(lines: List<ReceiptLine>): PrintOutcome = withContext(dispatcher) { printNow(lines) }

    private fun printNow(lines: List<ReceiptLine>): PrintOutcome {
        val sdk = NewPosPrinterSdk.load(classLoader)

        if (sdk == null) {
            Timber.i("printer: no NEWPOS printer SDK on this device")

            return PrintOutcome.NoPrinter
        }

        return try {
            sdk.print(lines.flatMap(::drawn))
        } catch (error: ReflectiveOperationException) {
            Timber.e(error, "printer: a NEWPOS SDK call failed")
            PrintOutcome.Failed(null)
        } catch (error: LinkageError) {
            Timber.e(error, "printer: the NEWPOS SDK does not match the calls this app makes")
            PrintOutcome.Failed(null)
        } catch (error: RuntimeException) {
            Timber.e(error, "printer: the NEWPOS SDK refused the receipt")
            PrintOutcome.Failed(null)
        }
    }

    private fun drawn(line: ReceiptLine): List<Pair<String, Paint>> {
        val paint =
            Paint().apply {
                textSize = textSizeOf(line.size)
                typeface = if (line.bold) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
            }
        val fitter = LineFitter(paperWidthPx, paint::measureText)

        return fitter.wrap(line.text).map { part -> (if (line.centered) fitter.center(part) else part) to paint }
    }

    private fun textSizeOf(size: ReceiptLine.Size): Float =
        when (size) {
            ReceiptLine.Size.SMALL -> SMALL_TEXT_PX
            ReceiptLine.Size.NORMAL -> NORMAL_TEXT_PX
            ReceiptLine.Size.LARGE -> LARGE_TEXT_PX
            ReceiptLine.Size.HUGE -> HUGE_TEXT_PX
        }

    companion object {
        /** 58 mm paper at 203 dpi; the customer's receipts fill it with 64 dashes at 16 px. */
        const val PAPER_WIDTH_PX = 384f
        const val PRINTER_PACKAGE = "com.pos.device.printer"

        private const val SMALL_TEXT_PX = 16f
        private const val NORMAL_TEXT_PX = 22f
        private const val LARGE_TEXT_PX = 30f
        private const val HUGE_TEXT_PX = 48f
    }
}

/** The reflected classes of the NEWPOS printer SDK; see [NewPosReceiptPrinter]. */
private class NewPosPrinterSdk(
    private val printer: Class<*>,
    private val task: Class<*>,
    private val canvas: Class<*>,
) {
    fun print(lines: List<Pair<String, Paint>>): PrintOutcome {
        val device = printer.getMethod("getInstance").invoke(null)
        val status = printer.getMethod("getStatus").invoke(device) as Int

        if (status == printer.getField("PRINTER_STATUS_PAPER_LACK").getInt(null)) return PrintOutcome.OutOfPaper
        if (status != printer.getField("PRINTER_OK").getInt(null)) return PrintOutcome.Failed(status)

        val page = canvas.getConstructor().newInstance()
        val drawText = canvas.getMethod("drawText", String::class.java, Paint::class.java)

        lines.forEach { (text, paint) -> drawText.invoke(page, text, paint) }

        val job = task.getConstructor().newInstance()

        task.single("setGray", 1).invoke(job, GRAY)
        task.single("setPrintCanvas", 1).invoke(job, page)

        val start =
            printer.methods.single {
                it.name == "startPrint" && it.parameterCount == 2 &&
                    it.parameterTypes[0] == task
            }

        start.invoke(device, job, listener(start.parameterTypes[1]))

        return PrintOutcome.Sent
    }

    private fun listener(type: Class<*>): Any =
        Proxy.newProxyInstance(type.classLoader, arrayOf(type)) { proxy, method, args ->
            when (method.name) {
                "equals" -> {
                    proxy === args?.firstOrNull()
                }

                "hashCode" -> {
                    System.identityHashCode(proxy)
                }

                "toString" -> {
                    "FacePayPrintListener"
                }

                else -> {
                    Timber.i("printer: %s codes=%s", method.name, args.orEmpty().filterIsInstance<Int>())
                    null
                }
            }
        }

    private fun Class<*>.single(
        name: String,
        parameters: Int,
    ): Method = methods.single { it.name == name && it.parameterCount == parameters }

    companion object {
        /** The print density the customer's app sets. */
        private const val GRAY = 130

        fun load(classLoader: ClassLoader?): NewPosPrinterSdk? =
            try {
                NewPosPrinterSdk(
                    printer = Class.forName("${NewPosReceiptPrinter.PRINTER_PACKAGE}.Printer", false, classLoader),
                    task = Class.forName("${NewPosReceiptPrinter.PRINTER_PACKAGE}.PrintTask", false, classLoader),
                    canvas = Class.forName("${NewPosReceiptPrinter.PRINTER_PACKAGE}.PrintCanvas", false, classLoader),
                )
            } catch (_: ClassNotFoundException) {
                null
            }
    }
}
