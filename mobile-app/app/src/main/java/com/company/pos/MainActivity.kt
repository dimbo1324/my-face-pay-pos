// -----------
// entry point
// -----------
// The launcher activity: Android opens the terminal's screen here; the work is in TerminalHost.
package com.company.pos

import android.os.Bundle
import androidx.activity.ComponentActivity
import com.company.pos.ui.terminal.TerminalHost

class MainActivity : ComponentActivity() {
    private val host by lazy { TerminalHost(this, (application as PosApplication).container) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        host.start()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        host.onFocusChanged(hasFocus)
    }

    override fun onDestroy() {
        host.release()
        super.onDestroy()
    }
}
