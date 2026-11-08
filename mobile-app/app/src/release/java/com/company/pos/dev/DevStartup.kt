package com.company.pos.dev

import android.content.Context
import timber.log.Timber

/** Release twin of the debug startup hook: it carries no developer tooling and imports nothing. */
object DevStartup {
    fun run(context: Context) {
        Timber.d("developer startup tasks are not part of this build: package=%s", context.packageName)
    }
}
