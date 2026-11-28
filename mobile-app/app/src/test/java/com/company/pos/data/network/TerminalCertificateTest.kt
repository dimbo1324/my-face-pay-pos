package com.company.pos.data.network

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TerminalCertificateTest {
    @Test
    fun without_a_keystore_identity_there_is_no_validity_date() {
        assertNull(KeystoreTerminalCertificate.notAfter())
    }
}
