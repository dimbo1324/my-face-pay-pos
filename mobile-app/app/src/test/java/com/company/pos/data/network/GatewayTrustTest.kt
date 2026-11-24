package com.company.pos.data.network

import com.company.pos.data.api.FaceCropDto
import com.company.pos.data.api.IdentificationRequestDto
import com.company.pos.data.api.LivenessDto
import com.company.pos.data.api.QualityDto
import java.io.IOException
import java.net.InetAddress
import java.security.cert.CertificateException
import javax.net.ssl.SSLPeerUnverifiedException
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.CertificatePinner
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The gateway certificate comes from a private CA (the stand's `cargo xtask pki`, the bank's
 * own), which no system trust store holds. The client must trust the configured CA, and only
 * that one, or no request ever gets past the handshake.
 */
class GatewayTrustTest {
    private val stand =
        HeldCertificate
            .Builder()
            .certificateAuthority(0)
            .commonName("Stand CA")
            .build()
    private val stranger =
        HeldCertificate
            .Builder()
            .certificateAuthority(0)
            .commonName("Other CA")
            .build()
    private val loopback = InetAddress.getByName("127.0.0.1")
    private val server = MockWebServer()

    @After
    fun stop() {
        server.close()
    }

    private fun gateway(issuer: HeldCertificate) =
        HeldCertificate
            .Builder()
            .commonName("gateway")
            .addSubjectAlternativeName("localhost")
            .addSubjectAlternativeName("127.0.0.1")
            .signedBy(issuer)
            .build()

    private fun startGateway(issuer: HeldCertificate) {
        val handshake =
            HandshakeCertificates
                .Builder()
                .heldCertificate(gateway(issuer), issuer.certificate)
                .build()

        server.useHttps(handshake.sslSocketFactory())
        server.enqueue(
            MockResponse
                .Builder()
                .code(200)
                .body("""{"requestId":"req-1","decision":"not_found"}""")
                .build(),
        )
        server.start(loopback, 0)
    }

    private fun client(
        caPem: String,
        pins: List<String> = emptyList(),
        requireClientCertificate: Boolean = false,
    ) = ApiClient(
        ApiConfig(
            baseUrl = "https://127.0.0.1:${server.port}/",
            userAgent = "FacePay-POS/test",
            connectTimeoutMs = 2_000,
            callTimeoutMs = 4_000,
            certificatePins = pins,
            requireClientCertificate = requireClientCertificate,
            gatewayCaPem = caPem,
        ),
    )

    private suspend fun identify(client: ApiClient) =
        client.terminalApi.identify(
            "req-1",
            "nonce-1",
            "2026-11-06T10:00:00Z",
            IdentificationRequestDto(
                crop = FaceCropDto("rgb24", 112, 112, "AAAA"),
                quality = QualityDto(0.9f, 120f, 0.4f),
                liveness = LivenessDto("uncertain", 0f, "none", "0"),
            ),
        )

    @Test
    fun `a gateway signed by the configured CA is reached`() =
        runTest {
            startGateway(stand)

            val answer = identify(client(stand.certificatePem()))

            assertEquals("not_found", answer.body()?.decision)
        }

    @Test
    fun `without the CA the private gateway is refused at the handshake`() =
        runTest {
            startGateway(stand)

            assertThrows(IOException::class.java) { kotlinx.coroutines.runBlocking { identify(client("")) } }
        }

    @Test
    fun `a gateway signed by another CA is refused even though a CA is configured`() =
        runTest {
            startGateway(stranger)

            assertThrows(IOException::class.java) {
                kotlinx.coroutines.runBlocking { identify(client(stand.certificatePem())) }
            }
        }

    @Test
    fun `the configured CA is the only trust, the system store is not a fallback`() {
        val trust = DeviceTls.trustManager(stand.certificatePem())

        trust.checkServerTrusted(arrayOf(gatewayChain(stand)), "ECDHE_ECDSA")
        assertThrows(CertificateException::class.java) {
            trust.checkServerTrusted(arrayOf(gatewayChain(stranger)), "ECDHE_ECDSA")
        }
    }

    @Test
    fun `without a configured CA a private CA is not trusted`() {
        assertThrows(CertificateException::class.java) {
            DeviceTls.trustManager("").checkServerTrusted(arrayOf(gatewayChain(stand)), "ECDHE_ECDSA")
        }
    }

    @Test
    fun `a bundle that holds no certificate stops the configuration`() {
        assertThrows(IllegalArgumentException::class.java) { GatewayCa.requireValid("not a certificate") }
        assertThrows(IllegalArgumentException::class.java) {
            GatewayCa.requireValid("-----BEGIN CERTIFICATE-----\nINVALID\n-----END CERTIFICATE-----")
        }
        assertTrue(runCatching { GatewayCa.requireValid("") }.isSuccess)
        assertTrue(runCatching { GatewayCa.requireValid("   ") }.isSuccess)
        assertTrue(runCatching { GatewayCa.requireValid(stand.certificatePem()) }.isSuccess)
    }

    @Test
    fun `a bundle with multiple CAs trusts both issuers`() {
        val bundle = stand.certificatePem() + "\n" + stranger.certificatePem()
        val trust = DeviceTls.trustManager(bundle)

        trust.checkServerTrusted(arrayOf(gatewayChain(stand)), "ECDHE_ECDSA")
        trust.checkServerTrusted(arrayOf(gatewayChain(stranger)), "ECDHE_ECDSA")
    }

    @Test
    fun `certificate pin matches allow the gateway while a mismatched pin fails closed`() =
        runTest {
            startGateway(stand)

            val matchingPin = CertificatePinner.pin(stand.certificate)
            val wrongPin = CertificatePinner.pin(stranger.certificate)

            assertEquals("not_found", identify(client(stand.certificatePem(), listOf(matchingPin))).body()?.decision)
            assertThrows(SSLPeerUnverifiedException::class.java) {
                kotlinx.coroutines.runBlocking { identify(client(stand.certificatePem(), listOf(wrongPin))) }
            }
        }

    @Test
    fun `requiring a client certificate without a keystore identity refuses to build the HTTP client`() {
        startGateway(stand)

        assertThrows(IllegalStateException::class.java) {
            client(stand.certificatePem(), requireClientCertificate = true).httpClient()
        }
    }

    @Test
    fun `certificate pin validation rejects wrong prefixes, malformed base64 and low-entropy placeholders`() {
        val validPin = "sha256/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdA="
        val exactTwelveDistinct = "sha256/" + "ABCDEFGHIJK" + "A".repeat(32) + "="
        val elevenDistinct = "sha256/" + "ABCDEFGHIJ".repeat(4) + "AAA="

        assertTrue(CertificatePins.isValid(validPin))
        assertTrue(CertificatePins.isValid(exactTwelveDistinct))
        assertTrue(CertificatePins.isValid(CertificatePinner.pin(stand.certificate)))

        val invalidPins =
            listOf(
                "",
                "md5/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdA=",
                "sha1/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdA=",
                "SHA256/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdA=",
                "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdA=",
                // Wrong length (43 and 45 chars after prefix).
                "sha256/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcA=",
                "sha256/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdeA=",
                // Invalid trailing base64 character (not in [AEIMQUYcgkosw048]).
                "sha256/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdB=",
                // Missing padding or URL-safe base64 characters.
                "sha256/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdAA",
                "sha256/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789-_abcdA=",
                // Low-entropy placeholder below 12 distinct characters.
                "sha256/" + "A".repeat(43) + "=",
                elevenDistinct,
            )

        invalidPins.forEach { pin ->
            assertFalse("accepted invalid pin: $pin", CertificatePins.isValid(pin))
            assertThrows(IllegalArgumentException::class.java) { CertificatePins.requireValid(listOf(pin)) }
        }
    }

    private fun gatewayChain(issuer: HeldCertificate) =
        HeldCertificate
            .Builder()
            .commonName("gateway")
            .addSubjectAlternativeName("gateway.test")
            .signedBy(issuer)
            .build()
            .certificate
}
