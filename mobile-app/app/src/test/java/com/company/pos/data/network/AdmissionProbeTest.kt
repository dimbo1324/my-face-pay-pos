package com.company.pos.data.network

import com.company.pos.fx.ExchangeRatesApi
import com.company.pos.fx.ExchangeRatesDto
import com.company.pos.testing.FixedWallClock
import java.io.IOException
import kotlinx.coroutines.test.runTest
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import retrofit2.Response

class AdmissionProbeTest {
    private class FakeApi(
        private val status: Int = 200,
        private val failure: IOException? = null,
    ) : ExchangeRatesApi {
        val requests = mutableListOf<Triple<String, String, String>>()

        override suspend fun exchangeRates(
            requestId: String,
            nonce: String,
            timestamp: String,
        ): Response<ExchangeRatesDto> {
            requests += Triple(requestId, nonce, timestamp)
            failure?.let { throw it }

            return if (status in 200..299) {
                Response.success(status, ExchangeRatesDto(null, null, null, null, null))
            } else {
                Response.error(status, "{}".toResponseBody())
            }
        }
    }

    private val nonces =
        object : NonceGenerator {
            override fun next() = "nonce-0123456789abcdefghij"
        }

    @Test
    fun the_status_says_whether_the_gateway_admits_the_terminal() {
        assertEquals(AdmissionCheck.Admitted, GatewayAdmissionProbe.classify(200))
        assertEquals(AdmissionCheck.UnknownTerminal, GatewayAdmissionProbe.classify(401))
        assertEquals(AdmissionCheck.Blocked, GatewayAdmissionProbe.classify(403))
        assertEquals(AdmissionCheck.Unverified(404), GatewayAdmissionProbe.classify(404))
        assertEquals(AdmissionCheck.Unverified(503), GatewayAdmissionProbe.classify(503))
        assertEquals(AdmissionCheck.Refused(400), GatewayAdmissionProbe.classify(400))
        assertEquals(AdmissionCheck.Refused(500), GatewayAdmissionProbe.classify(500))
    }

    @Test
    fun the_request_is_signed_like_every_terminal_request() =
        runTest {
            val api = FakeApi(status = 401)
            val result = GatewayAdmissionProbe(api, FixedWallClock(), nonces).check()

            assertEquals(AdmissionCheck.UnknownTerminal, result)

            val (requestId, nonce, timestamp) = api.requests.single()

            assertEquals(36, requestId.length)
            assertEquals("nonce-0123456789abcdefghij", nonce)
            assertTrue(timestamp.endsWith("Z"))
        }

    @Test
    fun no_answer_is_unreachable() =
        runTest {
            val result = GatewayAdmissionProbe(FakeApi(failure = IOException("down")), FixedWallClock(), nonces).check()

            assertEquals(AdmissionCheck.Unreachable, result)
        }
}
