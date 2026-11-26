package com.company.pos.data.network

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyAttestationProviderTest {
    @Test
    fun sha256HexProducesLowercase64CharFingerprint() {
        val hash = KeyAttestationProvider.sha256Hex("facepay-terminal-cert".toByteArray())
        assertEquals(64, hash.length)
        assertTrue(hash.all { it in '0'..'9' || it in 'a'..'f' })
    }

    @Test
    fun encodeCertPemWrapsDerInStandardPemHeaders() {
        val pem = KeyAttestationProvider.encodeCertPem(byteArrayOf(0x30, 0x03, 0x01, 0x01, 0x00))
        assertTrue(pem.startsWith("-----BEGIN CERTIFICATE-----\n"))
        assertTrue(pem.endsWith("\n-----END CERTIFICATE-----"))
        assertTrue(pem.contains("MAMBAQA="))
    }
}
