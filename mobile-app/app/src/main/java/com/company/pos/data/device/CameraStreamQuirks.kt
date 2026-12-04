package com.company.pos.data.device

import android.content.Context

/** Which cameras of this terminal are known to need one stream. */
interface CameraStreamQuirks {
    fun needsSingleStream(cameraId: String): Boolean

    fun rememberSingleStream(cameraId: String)
}

class PreferencesCameraStreamQuirks(
    context: Context,
) : CameraStreamQuirks {
    private val preferences = context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    override fun needsSingleStream(cameraId: String): Boolean = preferences.getBoolean(key(cameraId), false)

    override fun rememberSingleStream(cameraId: String) {
        preferences.edit().putBoolean(key(cameraId), true).apply()
    }

    private fun key(cameraId: String) = "single_stream_$cameraId"

    private companion object {
        const val FILE = "camera_stream_quirks"
    }
}
