package com.company.pos.data.network

import com.company.pos.data.api.FaceCropDto
import com.company.pos.data.api.IdentificationRequestDto
import com.company.pos.data.api.LivenessDto
import com.company.pos.data.api.QualityDto
import java.io.IOException
import java.security.cert.CertificateException
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.After
import org.junit.Assert.assertEquals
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
        server.start()
    }

    private fun client(caPem: String) =
        ApiClient(
            ApiConfig(
                baseUrl = "https://localhost:${server.port}/",
                userAgent = "FacePay-POS/test",
                connectTimeoutMs = 2_000,
                callTimeoutMs = 4_000,
                certificatePins = emptyList(),
                requireClientCertificate = false,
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
        assertTrue(runCatching { GatewayCa.requireValid("") }.isSuccess)
        assertTrue(runCatching { GatewayCa.requireValid(stand.certificatePem()) }.isSuccess)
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
