package com.company.pos.data.repository

import com.company.pos.data.api.MoneyDto
import com.company.pos.data.api.PaymentRequestDto
import com.company.pos.data.api.PaymentResponseDto
import com.company.pos.data.api.TerminalApi
import com.company.pos.data.api.VoidResponseDto
import com.company.pos.data.network.NonceGenerator
import com.company.pos.data.network.Rfc3339
import com.company.pos.data.network.WallClock
import com.company.pos.domain.DeclineReason
import com.company.pos.domain.PaymentId
import com.company.pos.domain.SaleOutcome
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.VoidOutcome
import com.google.gson.JsonParseException
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import retrofit2.Response
import timber.log.Timber

/** Charges an identified customer and cancels a charge. Money moves here, so every doubt fails closed. */
interface PaymentRepository {
    /**
     * Never throws except for cancellation. Only an explicit `approved` answer for the same
     * request id carrying a valid payment id comes back as [SaleOutcome.Approved]; anything
     * unclear is [SaleOutcome.NotConfirmed], which means the customer may still have been charged.
     */
    suspend fun pay(request: SaleRequest): SaleOutcome

    /**
     * Never throws except for cancellation. Only an explicit `voided` answer for [paymentId]
     * is [VoidOutcome.Voided]; [requestId] is a new idempotency key per void attempt.
     */
    suspend fun cancel(
        paymentId: PaymentId,
        requestId: String,
    ): VoidOutcome
}

/**
 * Talks to the gateway payment endpoints. A call whose result is unknown (transport error,
 * server error, malformed or `unknown` answer) is repeated once with the same request id,
 * which the gateway answers from its stored result, and a fresh nonce; there is never a third
 * attempt. Nothing biometric is part of these calls.
 */
class GatewayPaymentRepository(
    private val api: TerminalApi,
    private val clock: WallClock,
    private val nonces: NonceGenerator,
    private val dispatcher: CoroutineDispatcher = Dispatchers.IO,
) : PaymentRepository {
    override suspend fun pay(request: SaleRequest): SaleOutcome =
        withContext(dispatcher) {
            Timber.i("payment started: request=%s", request.requestId)

            val started =
                kotlin.time.TimeSource.Monotonic
                    .markNow()
            val outcome =
                attempt(request.requestId, "payment") { attemptNumber ->
                    sendSale(request, attemptNumber)
                }

            Timber.i(
                "payment finished: request=%s outcome=%s elapsed_ms=%d",
                request.requestId,
                outcome.describe(),
                started.elapsedNow().inWholeMilliseconds,
            )

            outcome
        }

    override suspend fun cancel(
        paymentId: PaymentId,
        requestId: String,
    ): VoidOutcome =
        withContext(dispatcher) {
            Timber.i("void started: request=%s payment=%s", requestId, paymentId)

            val outcome =
                attempt(requestId, "void") { attemptNumber ->
                    sendVoid(paymentId, requestId, attemptNumber)
                }

            Timber.i("void finished: request=%s outcome=%s", requestId, outcome.javaClass.simpleName)

            outcome
        }

    private suspend fun <T> attempt(
        requestId: String,
        operation: String,
        send: suspend (Int) -> Attempt<T>,
    ): T {
        val first = send(1)

        if (first is Attempt.Final) {
            return first.outcome
        }

        Timber.w("%s result unknown, repeating once under the same request id: request=%s", operation, requestId)

        return when (val second = send(2)) {
            is Attempt.Final -> second.outcome
            is Attempt.Unknown -> second.fallback
        }
    }

    private suspend fun sendSale(
        request: SaleRequest,
        attemptNumber: Int,
    ): Attempt<SaleOutcome> =
        try {
            val response =
                api.pay(
                    requestId = request.requestId,
                    nonce = nonces.next(),
                    timestamp = Rfc3339.format(clock.now()),
                    body = toDto(request),
                )

            interpretSale(response, request.requestId)
        } catch (error: CancellationException) {
            throw error
        } catch (error: IOException) {
            Timber.w(error, "payment transport failure: request=%s attempt=%d", request.requestId, attemptNumber)
            UNKNOWN_SALE
        } catch (error: JsonParseException) {
            Timber.w(error, "payment answer is not valid JSON: request=%s attempt=%d", request.requestId, attemptNumber)
            UNKNOWN_SALE
        }

    private suspend fun sendVoid(
        paymentId: PaymentId,
        requestId: String,
        attemptNumber: Int,
    ): Attempt<VoidOutcome> =
        try {
            val response =
                api.voidPayment(
                    paymentId = paymentId.value,
                    requestId = requestId,
                    nonce = nonces.next(),
                    timestamp = Rfc3339.format(clock.now()),
                )

            interpretVoid(response, paymentId, requestId)
        } catch (error: CancellationException) {
            throw error
        } catch (error: IOException) {
            Timber.w(error, "void transport failure: request=%s attempt=%d", requestId, attemptNumber)
            UNKNOWN_VOID
        } catch (error: JsonParseException) {
            Timber.w(error, "void answer is not valid JSON: request=%s attempt=%d", requestId, attemptNumber)
            UNKNOWN_VOID
        }

    private fun toDto(request: SaleRequest): PaymentRequestDto =
        PaymentRequestDto(
            identificationRequestId = request.identificationRequestId,
            amount = MoneyDto(request.amount.minor, request.amount.currency.code),
            reference = null,
        )

    private fun interpretSale(
        response: Response<PaymentResponseDto>,
        requestId: String,
    ): Attempt<SaleOutcome> {
        if (!response.isSuccessful) {
            Timber.w("payment refused by status: request=%s status=%d", requestId, response.code())

            return if (response.code() >= GatewayWire.HTTP_SERVER_ERROR) {
                UNKNOWN_SALE
            } else {
                Attempt.Final(SaleOutcome.NotConfirmed)
            }
        }

        val body = response.body()

        if (body == null || body.requestId != requestId) {
            Timber.w("payment answer does not belong to the request: request=%s", requestId)

            return Attempt.Final(SaleOutcome.NotConfirmed)
        }

        return when (body.status) {
            GatewayWire.PAYMENT_STATUS_APPROVED -> {
                approved(body, requestId)
            }

            GatewayWire.PAYMENT_STATUS_DECLINED -> {
                Attempt.Final(SaleOutcome.Declined(declineReason(body.reason)))
            }

            GatewayWire.PAYMENT_STATUS_UNKNOWN -> {
                UNKNOWN_SALE
            }

            else -> {
                Timber.w("payment answer has an unexpected status: request=%s", requestId)
                Attempt.Final(SaleOutcome.NotConfirmed)
            }
        }
    }

    private fun approved(
        body: PaymentResponseDto,
        requestId: String,
    ): Attempt<SaleOutcome> {
        val paymentId = PaymentId.parseOrNull(body.paymentId)

        if (paymentId == null) {
            Timber.w("approved answer carries no valid payment id: request=%s", requestId)

            return Attempt.Final(SaleOutcome.NotConfirmed)
        }

        return Attempt.Final(SaleOutcome.Approved(paymentId))
    }

    private fun declineReason(reason: String?): DeclineReason =
        when (reason) {
            GatewayWire.DECLINE_INSUFFICIENT_FUNDS -> DeclineReason.INSUFFICIENT_FUNDS
            GatewayWire.DECLINE_NOT_PERMITTED -> DeclineReason.NOT_PERMITTED
            GatewayWire.DECLINE_LIMIT_EXCEEDED -> DeclineReason.LIMIT_EXCEEDED
            GatewayWire.DECLINE_DECISION_INVALID -> DeclineReason.DECISION_INVALID
            GatewayWire.DECLINE_PROCESSOR_UNAVAILABLE -> DeclineReason.PROCESSOR_UNAVAILABLE
            else -> DeclineReason.UNSPECIFIED
        }

    private fun interpretVoid(
        response: Response<VoidResponseDto>,
        paymentId: PaymentId,
        requestId: String,
    ): Attempt<VoidOutcome> {
        if (!response.isSuccessful) {
            Timber.w("void refused by status: request=%s status=%d", requestId, response.code())

            return if (response.code() >= GatewayWire.HTTP_SERVER_ERROR) {
                UNKNOWN_VOID
            } else {
                Attempt.Final(VoidOutcome.NotConfirmed)
            }
        }

        val body = response.body()

        if (body == null || PaymentId.parseOrNull(body.paymentId) != paymentId) {
            Timber.w("void answer does not belong to the payment: request=%s", requestId)

            return Attempt.Final(VoidOutcome.NotConfirmed)
        }

        return when (body.status) {
            GatewayWire.PAYMENT_STATUS_VOIDED -> Attempt.Final(VoidOutcome.Voided)
            GatewayWire.PAYMENT_STATUS_UNKNOWN -> UNKNOWN_VOID
            else -> Attempt.Final(VoidOutcome.NotConfirmed)
        }
    }

    private fun SaleOutcome.describe(): String =
        when (this) {
            is SaleOutcome.Declined -> "Declined(${reason.name})"
            else -> javaClass.simpleName
        }

    /** One HTTP attempt: either a settled answer, or no answer worth trusting yet. */
    private sealed interface Attempt<out T> {
        data class Final<T>(
            val outcome: T,
        ) : Attempt<T>

        data class Unknown<T>(
            val fallback: T,
        ) : Attempt<T>
    }

    private companion object {
        val UNKNOWN_SALE: Attempt<SaleOutcome> = Attempt.Unknown(SaleOutcome.NotConfirmed)
        val UNKNOWN_VOID: Attempt<VoidOutcome> = Attempt.Unknown(VoidOutcome.NotConfirmed)
    }
}
