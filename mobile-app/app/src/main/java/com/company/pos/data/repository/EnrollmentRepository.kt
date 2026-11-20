package com.company.pos.data.repository

import com.company.pos.data.api.ConsentDto
import com.company.pos.data.api.EnrollmentRequestDto
import com.company.pos.data.api.EnrollmentResponseDto
import com.company.pos.data.api.TerminalApi
import com.company.pos.data.network.NonceGenerator
import com.company.pos.data.network.Rfc3339
import com.company.pos.data.network.WallClock
import com.company.pos.domain.EnrollmentConsent
import com.company.pos.domain.EnrollmentOutcome
import com.company.pos.domain.EnrollmentRefusal
import com.company.pos.domain.FaceCapture
import com.google.gson.JsonParseException
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import retrofit2.Response
import timber.log.Timber

/**
 * One enrollment attempt: the request id and the idempotency key stay the same for every send
 * of the attempt, so the gateway answers a resend with its first answer instead of enrolling the
 * face again.
 */
data class EnrollmentAttempt(
    val requestId: String,
    val idempotencyKey: String,
)

/** Registers the face of the person in front of the terminal, in operator mode. */
interface EnrollmentRepository {
    /**
     * Never throws except for cancellation and never reads anything unclear as [EnrollmentOutcome.Enrolled].
     */
    suspend fun enroll(
        capture: FaceCapture,
        consent: EnrollmentConsent,
        attempt: EnrollmentAttempt,
    ): EnrollmentOutcome
}

class GatewayEnrollmentRepository(
    private val api: TerminalApi,
    private val clock: WallClock,
    private val nonces: NonceGenerator,
    private val dispatcher: CoroutineDispatcher = Dispatchers.IO,
) : EnrollmentRepository {
    override suspend fun enroll(
        capture: FaceCapture,
        consent: EnrollmentConsent,
        attempt: EnrollmentAttempt,
    ): EnrollmentOutcome =
        withContext(dispatcher) {
            Timber.i("enroll started: request=%s crop_bytes=%d", attempt.requestId, capture.rgb.size)

            val outcome = send(capture, consent, attempt)

            Timber.i("enroll finished: request=%s outcome=%s", attempt.requestId, describe(outcome))

            outcome
        }

    private suspend fun send(
        capture: FaceCapture,
        consent: EnrollmentConsent,
        attempt: EnrollmentAttempt,
    ): EnrollmentOutcome =
        try {
            val response =
                api.enroll(
                    requestId = attempt.requestId,
                    nonce = nonces.next(),
                    timestamp = Rfc3339.format(clock.now()),
                    idempotencyKey = attempt.idempotencyKey,
                    body =
                        EnrollmentRequestDto(
                            crop = CaptureWire.crop(capture),
                            quality = CaptureWire.quality(capture),
                            liveness = CaptureWire.liveness(capture),
                            consent = ConsentDto(consent.version, Rfc3339.format(consent.grantedAt)),
                            context = CaptureWire.context(capture),
                        ),
                )

            interpret(response, attempt.requestId)
        } catch (error: CancellationException) {
            throw error
        } catch (error: IOException) {
            Timber.w(error, "enroll transport failure: request=%s", attempt.requestId)
            EnrollmentOutcome.Unconfirmed
        } catch (error: JsonParseException) {
            Timber.w(error, "enroll answer is not valid JSON: request=%s", attempt.requestId)
            EnrollmentOutcome.Unconfirmed
        }

    private fun interpret(
        response: Response<EnrollmentResponseDto>,
        requestId: String,
    ): EnrollmentOutcome {
        if (!response.isSuccessful) {
            Timber.w("enroll refused by status: request=%s status=%d", requestId, response.code())

            return refusalByStatus(response.code())
        }

        val body = response.body()

        if (body == null || body.requestId != requestId || body.accepted == null) {
            Timber.w("enroll answer does not belong to the request: request=%s", requestId)

            return EnrollmentOutcome.Unconfirmed
        }

        if (body.accepted) {
            val userId = body.userId

            return if (userId != null && CaptureWire.isUuid(userId)) {
                EnrollmentOutcome.Enrolled(userId)
            } else {
                Timber.w("accepted enrollment names no valid user: request=%s", requestId)
                EnrollmentOutcome.Unconfirmed
            }
        }

        if (body.duplicateOfUserId != null) {
            return EnrollmentOutcome.AlreadyEnrolled
        }

        return EnrollmentOutcome.Refused(
            when (body.refusal) {
                "liveness_failed" -> EnrollmentRefusal.LIVENESS
                "quality_rejected" -> EnrollmentRefusal.QUALITY
                else -> EnrollmentRefusal.REJECTED
            },
        )
    }

    private fun refusalByStatus(status: Int): EnrollmentOutcome =
        when {
            status == HTTP_UNAUTHORIZED || status == HTTP_FORBIDDEN -> {
                EnrollmentOutcome.Refused(EnrollmentRefusal.NOT_PERMITTED)
            }

            status == HTTP_CONFLICT -> {
                EnrollmentOutcome.Refused(EnrollmentRefusal.REPLAYED)
            }

            status == HTTP_UNPROCESSABLE -> {
                EnrollmentOutcome.Refused(EnrollmentRefusal.CONSENT_REQUIRED)
            }

            status == HTTP_TOO_MANY_REQUESTS -> {
                EnrollmentOutcome.Refused(EnrollmentRefusal.RATE_LIMITED)
            }

            status == HTTP_REQUEST_TIMEOUT || status >= HTTP_SERVER_ERROR -> {
                EnrollmentOutcome.Unconfirmed
            }

            else -> {
                EnrollmentOutcome.Refused(EnrollmentRefusal.REJECTED)
            }
        }

    private fun describe(outcome: EnrollmentOutcome): String =
        when (outcome) {
            is EnrollmentOutcome.Refused -> "Refused(${outcome.reason.name})"
            else -> outcome.javaClass.simpleName
        }

    private companion object {
        const val HTTP_UNAUTHORIZED = 401
        const val HTTP_FORBIDDEN = 403
        const val HTTP_REQUEST_TIMEOUT = 408
        const val HTTP_CONFLICT = 409
        const val HTTP_UNPROCESSABLE = 422
        const val HTTP_TOO_MANY_REQUESTS = 429
        const val HTTP_SERVER_ERROR = 500
    }
}
