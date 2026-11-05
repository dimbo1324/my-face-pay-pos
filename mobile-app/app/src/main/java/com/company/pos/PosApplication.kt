package com.company.pos

import android.app.Application
import com.company.pos.logging.PosLogging

class PosApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        PosLogging.install(this)
    }
}
