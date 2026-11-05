package com.company.pos.data.repository

import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import kotlinx.coroutines.delay

/** Демо-реализация для debug-сборок. Никогда не подключается в release. */
class FakeBiometricRepository : BiometricRepository {
    enum class Scenario { Success, Declined, InsufficientFunds, NoConnection }

    private val scenarios =
        listOf(
            Scenario.Success,
            Scenario.Success,
            Scenario.InsufficientFunds,
            Scenario.Success,
            Scenario.NoConnection,
            Scenario.Declined,
        )
    private val names = listOf("Иван", "Александра", "Константин Константинопольский")
    private var index = 0

    override suspend fun verifyFace(
        embedding: FloatArray,
        amountMinor: Long,
        transactionId: String,
        terminalId: String,
        merchantId: String,
    ): NetworkResult<VerifyResponse> {
        delay(1200)
        val scenario = scenarios[index % scenarios.size]
        val name = names[index % names.size]
        index++
        return when (scenario) {
            Scenario.Success -> {
                NetworkResult.Success(
                    VerifyResponse("AUTHORIZED", true, "tx-demo", "u-1", name, "•• 0034", null),
                )
            }

            Scenario.Declined -> {
                NetworkResult.Success(
                    VerifyResponse("REJECTED", false, null, null, null, null, null),
                )
            }

            Scenario.InsufficientFunds -> {
                NetworkResult.Success(
                    VerifyResponse("INSUFFICIENT_FUNDS", false, null, null, null, null, null),
                )
            }

            Scenario.NoConnection -> {
                NetworkResult.Timeout
            }
        }
    }
}
