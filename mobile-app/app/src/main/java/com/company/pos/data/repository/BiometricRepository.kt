package com.company.pos.data.repository

import com.company.pos.data.api.BiometricApiService
import com.company.pos.data.api.VerifyRequest
import com.company.pos.data.api.VerifyResponse
import com.company.pos.data.network.NetworkResult
import com.company.pos.domain.Money
import java.io.IOException
import java.net.SocketTimeoutException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import timber.log.Timber

/** Identity of this terminal towards the backend. */
data class TerminalIdentity(
    val terminalId: String,
    val merchantId: String,
)

/** Asks the backend to identify the customer and authorise [amount]. */
interface BiometricRepository {
    suspend fun verifyFace(
        embedding: FloatArray,
        amount: Money,
        transactionId: String,
    ): NetworkResult<VerifyResponse>
}

class BiometricRepositoryImpl(
    private val apiService: BiometricApiService,
    private val identity: TerminalIdentity,
    private val clock: () -> Long = System::currentTimeMillis,
    private val dispatcher: CoroutineDispatcher = Dispatchers.IO,
) : BiometricRepository {
    override suspend fun verifyFace(
        embedding: FloatArray,
        amount: Money,
        transactionId: String,
    ): NetworkResult<VerifyResponse> =
        withContext(dispatcher) {
            val request =
                VerifyRequest(
                    requestId = transactionId,
                    terminalId = identity.terminalId,
                    merchantId = identity.merchantId,
                    amountMinor = amount.minor,
                    currency = amount.currency.code,
                    embedding = embedding.toList(),
                    timestamp = clock(),
                )

            Timber.i(
                "verify started: request=%s amount=%d %s embedding_dimension=%d",
                transactionId,
                amount.minor,
                amount.currency.code,
                embedding.size,
            )

            val result = call(request)

            Timber.i("verify finished: request=%s result=%s", transactionId, result.javaClass.simpleName)

            result
        }

    private suspend fun call(request: VerifyRequest): NetworkResult<VerifyResponse> =
        try {
            val response = apiService.verifyFaceEmbedding(request)
            val body = response.body()

            when {
                response.isSuccessful && body != null -> NetworkResult.Success(body)
                response.isSuccessful -> NetworkResult.ApiError(response.code(), "empty response body")
                else -> NetworkResult.ApiError(response.code(), response.message())
            }
        } catch (error: CancellationException) {
            throw error
        } catch (error: SocketTimeoutException) {
            Timber.w(error, "verify timed out")
            NetworkResult.Timeout
        } catch (error: IOException) {
            Timber.w(error, "verify network failure")
            NetworkResult.NetworkError(error)
        }
}
