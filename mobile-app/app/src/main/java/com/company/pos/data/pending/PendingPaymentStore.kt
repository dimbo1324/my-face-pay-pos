package com.company.pos.data.pending

import android.content.SharedPreferences
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.SaleRequest
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import timber.log.Timber

/**
 * Durable record of the one sale that may have reached the gateway without an answer being seen.
 * At most one attempt is unresolved at a time.
 */
interface PendingPaymentStore {
    /** The unresolved attempt, read once at start and kept current by [save] and [clear]. */
    val pending: StateFlow<PendingPayment?>

    /**
     * Writes [payment] durably before the sale is sent. False when it could not be stored or when
     * another attempt is still unresolved; the caller must not send the sale then.
     */
    suspend fun save(payment: PendingPayment): Boolean

    /**
     * Forgets the attempt [requestId], once its outcome is final and shown. A different request id
     * leaves the record alone. False when the record could not be removed.
     */
    suspend fun clear(requestId: String): Boolean
}

/**
 * [PendingPaymentStore] backed by [SharedPreferences]. All fields go out in one synchronous write
 * that replaces the file atomically, so a record is either complete or absent. Writes run on
 * [dispatcher], never on the main thread.
 */
class SharedPreferencesPendingPaymentStore(
    private val preferences: SharedPreferences,
    private val dispatcher: CoroutineDispatcher = Dispatchers.IO,
) : PendingPaymentStore {
    private val lock = Any()
    private val state = MutableStateFlow(read())

    override val pending: StateFlow<PendingPayment?> = state.asStateFlow()

    override suspend fun save(payment: PendingPayment): Boolean =
        withContext(dispatcher) {
            synchronized(lock) {
                val requestId = payment.request.requestId
                val existing = state.value

                if (existing != null && existing.request.requestId != requestId) {
                    Timber.e("pending payment refused, another attempt is unresolved: request=%s", requestId)

                    return@synchronized false
                }

                val saved =
                    preferences
                        .edit()
                        .putString(KEY_REQUEST_ID, requestId)
                        .putString(KEY_IDENTIFICATION_ID, payment.request.identificationRequestId)
                        .putLong(KEY_AMOUNT_MINOR, payment.amount.minor)
                        .putString(KEY_CURRENCY, payment.amount.currency.code)
                        .putLong(KEY_CREATED_AT, payment.createdAtEpochSeconds)
                        .commit()

                if (saved) {
                    state.value = payment
                    Timber.i("pending payment saved: request=%s", requestId)
                } else {
                    Timber.e("pending payment could not be written: request=%s", requestId)
                }

                saved
            }
        }

    override suspend fun clear(requestId: String): Boolean =
        withContext(dispatcher) {
            synchronized(lock) {
                val existing = state.value

                if (existing == null || existing.request.requestId != requestId) {
                    Timber.w("pending payment clear ignored, no such attempt: request=%s", requestId)

                    return@synchronized existing == null
                }

                val cleared = preferences.edit().clear().commit()

                if (cleared) {
                    state.value = null
                    Timber.i("pending payment cleared: request=%s", requestId)
                } else {
                    Timber.e("pending payment could not be removed: request=%s", requestId)
                }

                cleared
            }
        }

    /**
     * An unreadable record cannot be asked about at the gateway, so it is dropped with an error
     * in the log; the atomic write makes this reachable only through outside tampering.
     */
    private fun read(): PendingPayment? {
        if (!preferences.contains(KEY_REQUEST_ID)) {
            return null
        }

        val payment = parse()

        if (payment == null) {
            Timber.e("pending payment record is unreadable and was dropped")
            preferences.edit().clear().commit()
        } else {
            Timber.w("unresolved pending payment found: request=%s", payment.request.requestId)
        }

        return payment
    }

    private fun parse(): PendingPayment? {
        val requestId = preferences.getString(KEY_REQUEST_ID, null)
        val identificationId = preferences.getString(KEY_IDENTIFICATION_ID, null)
        val currency = Currency.entries.firstOrNull { it.code == preferences.getString(KEY_CURRENCY, null) }
        val minor = preferences.getLong(KEY_AMOUNT_MINOR, 0L)
        val createdAt = preferences.getLong(KEY_CREATED_AT, -1L)

        if (requestId.isNullOrBlank() || identificationId.isNullOrBlank() || currency == null) {
            return null
        }

        if (minor <= 0L || createdAt < 0L) {
            return null
        }

        return PendingPayment(SaleRequest(requestId, identificationId, Money(minor, currency)), createdAt)
    }

    companion object {
        const val FILE_NAME = "pending_payment"
        private const val KEY_REQUEST_ID = "request_id"
        private const val KEY_IDENTIFICATION_ID = "identification_request_id"
        private const val KEY_AMOUNT_MINOR = "amount_minor"
        private const val KEY_CURRENCY = "currency"
        private const val KEY_CREATED_AT = "created_at_epoch_seconds"
    }
}
