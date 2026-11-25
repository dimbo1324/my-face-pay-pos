package com.company.pos.data.repository

import com.company.pos.data.api.IdentificationRequestDto
import com.company.pos.data.api.IdentificationResponseDto
import com.company.pos.data.api.TerminalApi
import com.company.pos.data.network.NonceGenerator
import com.company.pos.data.network.Rfc3339
import com.company.pos.data.network.WallClock
import com.company.pos.domain.CustomerReference
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.IdentificationOutcome
import com.company.pos.domain.RefusalReason
import com.google.gson.JsonParseException
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import retrofit2.Response
import timber.log.Timber

/** Asks the backend who is in front of the terminal. */
interface IdentificationRepository {
    /**
     * Never throws except for cancellation and never maps an error to a match: anything that
     * is not an explicit `matched` answer for [requestId] comes back as a non-confirming outcome.
     */
    suspend fun identify(
        capture: FaceCapture,
        requestId: String,
    ): IdentificationOutcome
}

class GatewayIdentificationRepository(
    private val api: TerminalApi,
    private val clock: WallClock,
    private val nonces: NonceGenerator,
    private val dispatcher: CoroutineDispatcher = Dispatchers.IO,
) : IdentificationRepository {
    override suspend fun identify(
        capture: FaceCapture,
        requestId: String,
    ): IdentificationOutcome =
        withContext(dispatcher) {
            Timber.i(
                "identify started: request=%s crop_bytes=%d context_bytes=%d",
                requestId,
                capture.rgb.size,
                capture.context?.jpeg?.size ?: 0,
            )

            val started =
                kotlin.time.TimeSource.Monotonic
                    .markNow()
            val outcome = send(capture, requestId)

            Timber.i(
                "identify finished: request=%s outcome=%s elapsed_ms=%d",
                requestId,
                outcome.describe(),
                started.elapsedNow().inWholeMilliseconds,
            )

            outcome
        }

    private suspend fun send(
        capture: FaceCapture,
        requestId: String,
    ): IdentificationOutcome =
        try {
            val response =
                api.identify(
                    requestId = requestId,
                    nonce = nonces.next(),
                    timestamp = Rfc3339.format(clock.now()),
                    body = toRequest(capture),
                )

            interpret(response, requestId)
        } catch (error: CancellationException) {
            throw error
        } catch (error: IOException) {
            Timber.w(error, "identify transport failure: request=%s", requestId)
            UNAVAILABLE
        } catch (error: JsonParseException) {
            Timber.w(error, "identify answer is not valid JSON: request=%s", requestId)
            UNAVAILABLE
        }

    private fun toRequest(capture: FaceCapture): IdentificationRequestDto =
        IdentificationRequestDto(
            crop = CaptureWire.crop(capture),
            quality = CaptureWire.quality(capture),
            liveness = CaptureWire.liveness(capture),
            context = CaptureWire.context(capture),
        )

    private fun interpret(
        response: Response<IdentificationResponseDto>,
        requestId: String,
    ): IdentificationOutcome {
        if (!response.isSuccessful) {
            Timber.w("identify refused by status: request=%s status=%d", requestId, response.code())

            return when (response.code()) {
                GatewayWire.HTTP_CONFLICT -> IdentificationOutcome.Refused(RefusalReason.REPLAYED)
                GatewayWire.HTTP_TOO_MANY_REQUESTS -> IdentificationOutcome.Refused(RefusalReason.RATE_LIMITED)
                else -> UNAVAILABLE
            }
        }

        val body = response.body()

        if (body == null || body.requestId != requestId) {
            Timber.w("identify answer does not belong to the request: request=%s", requestId)

            return UNAVAILABLE
        }

        return when (body.decision) {
            GatewayWire.DECISION_MATCHED -> {
                matched(body, requestId)
            }

            GatewayWire.DECISION_NOT_FOUND -> {
                IdentificationOutcome.NotFound
            }

            GatewayWire.DECISION_AMBIGUOUS -> {
                IdentificationOutcome.Ambiguous
            }

            GatewayWire.DECISION_LIVENESS_FAILED -> {
                IdentificationOutcome.Refused(RefusalReason.LIVENESS)
            }

            GatewayWire.DECISION_QUALITY_REJECTED -> {
                IdentificationOutcome.Refused(RefusalReason.QUALITY)
            }

            GatewayWire.DECISION_MODEL_INCOMPATIBLE -> {
                UNAVAILABLE
            }

            else -> {
                Timber.w("identify answer has an unknown decision: request=%s", requestId)
                UNAVAILABLE
            }
        }
    }

    private fun matched(
        body: IdentificationResponseDto,
        requestId: String,
    ): IdentificationOutcome {
        val person = body.person
        val userId = person?.userId

        if (person == null || userId == null || !CaptureWire.isUuid(userId)) {
            Timber.w("matched answer carries no valid person: request=%s", requestId)

            return UNAVAILABLE
        }

        return IdentificationOutcome.Matched(
            CustomerReference(userId = userId, displayName = person.displayName?.takeIf { it.isNotBlank() }),
        )
    }

    private fun IdentificationOutcome.describe(): String =
        when (this) {
            is IdentificationOutcome.Refused -> "Refused(${reason.name})"
            else -> javaClass.simpleName
        }

    private companion object {
        val UNAVAILABLE = IdentificationOutcome.Refused(RefusalReason.UNAVAILABLE)
    }
}
