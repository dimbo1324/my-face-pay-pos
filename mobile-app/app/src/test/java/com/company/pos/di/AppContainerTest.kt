package com.company.pos.di

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.data.network.ApiConfig
import com.company.pos.data.pending.SharedPreferencesPendingPaymentStore
import com.company.pos.data.repository.GatewayIdentificationRepository
import com.company.pos.data.repository.GatewayPaymentRepository
import com.company.pos.domain.TerminalSettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class AppContainerTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()

    private val validPin = "sha256/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdA="

    private fun config(
        backendUrl: String = "https://gateway.test/",
        isDebug: Boolean = true,
        pins: List<String> = emptyList(),
        gatewayCaPem: String = "",
    ) = AppConfig(
        backendUrl = backendUrl,
        certificatePins = pins,
        connectTimeoutMs = 3_000L,
        callTimeoutMs = 8_000L,
        isDebug = isDebug,
        versionName = "1.0",
        gatewayCaPem = gatewayCaPem,
    )

    @Test
    fun `the gateway repository is wired and shared`() {
        val container = AppContainer(context, config())

        assertTrue(container.identificationRepository is GatewayIdentificationRepository)
        assertSame(container.identificationRepository, container.identificationRepository)
    }

    @Test
    fun `the gateway payment repository is wired and shared`() {
        val container = AppContainer(context, config())

        assertTrue(container.paymentRepository is GatewayPaymentRepository)
        assertSame(container.paymentRepository, container.paymentRepository)
    }

    @Test
    fun `the pending payment store is wired, shared and starts empty`() {
        val container = AppContainer(context, config())

        assertTrue(container.pendingPaymentStore is SharedPreferencesPendingPaymentStore)
        assertSame(container.pendingPaymentStore, container.pendingPaymentStore)
        assertNull(container.pendingPaymentStore.pending.value)
        assertSame(container.wallClock, container.wallClock)
    }

    @Test
    fun `every voice prompter is a new speech engine of its own`() {
        val container = AppContainer(context, config())
        val first = container.newVoicePrompter()

        assertTrue(first is com.company.pos.ui.feedback.TextToSpeechVoicePrompter)
        assertTrue(first !== container.newVoicePrompter())
        first.release()
    }

    @Test
    fun `settings come from shared preferences`() {
        assertEquals(TerminalSettings(), AppContainer(context, config()).settingsStore.settings.value)
    }

    @Test
    fun `the diagnostics model describes this build and keeps its secrets out`() {
        val screen = AppContainer(context, config(pins = emptyList())).newDiagnostics()
        val build = screen.state.value.build

        assertEquals("gateway.test", build.gatewayHost)
        assertEquals("1.0", build.versionName)
        assertEquals(0, build.pinCount)
        assertTrue(build.debug)
        assertFalse(build.gatewayCaConfigured)
        assertFalse("no terminal identity exists in a test", screen.state.value.clientCertificatePresent)
    }

    @Test
    fun `the shift readiness model is wired and waits for a tap`() {
        val readiness = AppContainer(context, config()).newShiftReadiness()

        assertFalse(readiness.state.value.running)
        assertNull(readiness.state.value.report)
        assertTrue(
            readiness.state.value.results
                .isEmpty(),
        )
    }

    @Test(expected = IllegalArgumentException::class)
    fun `a release build refuses to start without certificate pins`() {
        config(isDebug = false, pins = emptyList())
    }

    @Test
    fun `a release build refuses non-HTTPS URLs, malformed pins and malformed gateway CA PEM`() {
        assertThrows(IllegalArgumentException::class.java) {
            config(backendUrl = "http://gateway.test/", isDebug = false, pins = listOf(validPin))
        }
        assertThrows(IllegalArgumentException::class.java) {
            config(backendUrl = "ftp://gateway.test/", isDebug = false, pins = listOf(validPin))
        }
        assertThrows(IllegalArgumentException::class.java) {
            config(backendUrl = "", isDebug = false, pins = listOf(validPin))
        }
        assertThrows(IllegalArgumentException::class.java) {
            config(isDebug = false, pins = listOf("md5/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdA="))
        }
        assertThrows(IllegalArgumentException::class.java) {
            config(isDebug = false, pins = listOf("sha256/not-valid-base64!"))
        }
        assertThrows(IllegalArgumentException::class.java) {
            config(isDebug = false, pins = listOf(validPin), gatewayCaPem = "not a pem")
        }

        // Valid release configuration succeeds, and debug builds still allow http:// and empty pins.
        val release = config(backendUrl = "https://gateway.test/", isDebug = false, pins = listOf(validPin))
        val debugHttp = config(backendUrl = "http://10.0.2.2:8080/", isDebug = true, pins = emptyList())

        assertFalse(release.isDebug)
        assertTrue(debugHttp.isDebug)
    }

    @Test
    fun `api config enforces pin and gateway CA validation independently`() {
        assertThrows(IllegalArgumentException::class.java) {
            ApiConfig(
                baseUrl = "https://gateway.test/",
                userAgent = "FacePay-POS/1.0",
                connectTimeoutMs = 1_000L,
                callTimeoutMs = 2_000L,
                certificatePins = listOf("md5/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/abcdA="),
                requireClientCertificate = false,
            )
        }
        assertThrows(IllegalArgumentException::class.java) {
            ApiConfig(
                baseUrl = "https://gateway.test/",
                userAgent = "FacePay-POS/1.0",
                connectTimeoutMs = 1_000L,
                callTimeoutMs = 2_000L,
                certificatePins = listOf(validPin),
                requireClientCertificate = false,
                gatewayCaPem = "-----BEGIN CERTIFICATE-----\nbroken\n-----END CERTIFICATE-----",
            )
        }
    }

    @Test
    fun `build config values are read`() {
        val fromBuild = AppConfig.fromBuildConfig()

        assertTrue(fromBuild.backendUrl.startsWith("https://"))
        assertTrue(fromBuild.isDebug)
        assertTrue(fromBuild.callTimeoutMs > 0)
    }
}
