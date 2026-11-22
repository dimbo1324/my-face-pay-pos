// -----------
// entry point
// -----------
// Android creates this first when the app's process starts: logging, development set-up and the
// dependency container. The screen starts in MainActivity.
package com.company.pos

import android.app.Application
import com.company.pos.dev.DevStartup
import com.company.pos.di.AppConfig
import com.company.pos.di.AppContainer
import com.company.pos.logging.PosLogging

class PosApplication : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        PosLogging.install(this)
        DevStartup.run(this)
        container = AppContainer(this, AppConfig.fromBuildConfig())
    }
}
