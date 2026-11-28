package com.company.pos.data.network

import java.time.Instant

/** When the terminal's own mTLS certificate stops being valid; null when there is none. */
fun interface TerminalCertificate {
    fun notAfter(): Instant?
}

/** The certificate of the identity in the Android Keystore; only its validity date is read. */
object KeystoreTerminalCertificate : TerminalCertificate {
    override fun notAfter(): Instant? = DeviceTls.certificateNotAfter()
}
