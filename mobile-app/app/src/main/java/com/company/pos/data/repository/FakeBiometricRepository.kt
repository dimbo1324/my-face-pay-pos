package com.company.pos.data.repository

import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import com.company.pos.domain.Money
import kotlinx.coroutines.delay

/**
 * Demo backend for debug builds: cycles through every outcome so the whole UI can be shown
 * without a server. Never wired into release builds (see `AppContainer`).
 */
class FakeBiometricRepository(
    private val latencyMs: Long = DEFAULT_LATENCY_MS,
) : BiometricRepository {
    enum class Scenario { SUCCESS, DECLINED, INSUFFICIENT_FUNDS, NOT_RECOGNIZED, NO_CONNECTION }

    private val scenarios =
        listOf(
            Scenario.SUCCESS,
            Scenario.SUCCESS,
            Scenario.INSUFFICIENT_FUNDS,
            Scenario.SUCCESS,
            Scenario.NO_CONNECTION,
            Scenario.NOT_RECOGNIZED,
            Scenario.DECLINED,
        )
    private val names = listOf("Martina", "Santiago", "Valentina", "Joaquín")
    private var index = 0

    override suspend fun verifyFace(
        embedding: FloatArray,
        amount: Money,
        transactionId: String,
    ): NetworkResult<VerifyResponse> {
        delay(latencyMs)

        val scenario = scenarios[index % scenarios.size]
        val name = names[index % names.size]

        index++

        return when (scenario) {
            Scenario.SUCCESS -> {
                NetworkResult.Success(
                    VerifyResponse(
                        VerifyResponse.STATUS_AUTHORIZED,
                        true,
                        "tx-demo-$index",
                        "u-$index",
                        name,
                        "•• 4821",
                        null,
                    ),
                )
            }

            Scenario.DECLINED -> {
                NetworkResult.Success(declined(VerifyResponse.STATUS_REJECTED))
            }

            Scenario.INSUFFICIENT_FUNDS -> {
                NetworkResult.Success(declined(VerifyResponse.STATUS_INSUFFICIENT_FUNDS))
            }

            Scenario.NOT_RECOGNIZED -> {
                NetworkResult.Success(declined(VerifyResponse.STATUS_USER_NOT_FOUND))
            }

            Scenario.NO_CONNECTION -> {
                NetworkResult.Timeout
            }
        }
    }

    private fun declined(status: String): VerifyResponse = VerifyResponse(status, false, null, null, null, null, null)

    private companion object {
        const val DEFAULT_LATENCY_MS = 1_400L
    }
}
