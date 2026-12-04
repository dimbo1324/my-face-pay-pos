package com.pos.device.printer

import android.graphics.Paint

// A test-only stand-in for the NEWPOS system printer SDK, shaped like the calls the customer's
// app makes (internal/vendor/newpos-android, NewPosTerminal.printMTR). It never ships: the real
// classes come from the terminal's firmware.

class PrintCanvas {
    val texts = mutableListOf<String>()
    val sizes = mutableListOf<Float>()

    fun drawText(
        text: String,
        paint: Paint,
    ) {
        texts += text
        sizes += paint.textSize
    }
}

class PrintTask {
    var gray: Int = 0
    var canvas: PrintCanvas? = null

    fun setPrintCanvas(canvas: PrintCanvas) {
        this.canvas = canvas
    }
}

fun interface PrintListener {
    fun onFinish(
        code: Int,
        task: PrintTask,
    )
}

class Printer private constructor() {
    var status: Int = PRINTER_OK
    val started = mutableListOf<PrintTask>()
    var answer: Int? = 0
    var refusal: RuntimeException? = null

    fun startPrint(
        task: PrintTask,
        listener: PrintListener,
    ) {
        refusal?.let { throw it }
        started += task
        answer?.let { listener.onFinish(it, task) }
    }

    companion object {
        const val PRINTER_OK = 0
        const val PRINTER_STATUS_PAPER_LACK = 2

        private var instance = Printer()

        @JvmStatic
        fun getInstance(): Printer = instance

        fun reset(): Printer {
            instance = Printer()

            return instance
        }
    }
}
