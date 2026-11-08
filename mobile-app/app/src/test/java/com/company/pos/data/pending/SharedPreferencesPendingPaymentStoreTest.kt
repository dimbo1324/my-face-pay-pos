package com.company.pos.data.pending

import android.content.Context
import android.content.SharedPreferences
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.SaleRequest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class SharedPreferencesPendingPaymentStoreTest {
    private val preferences =
        ApplicationProvider
            .getApplicationContext<Context>()
            .getSharedPreferences("pending-payment-test", Context.MODE_PRIVATE)
            .also { it.edit().clear().commit() }

    private val payment =
        PendingPayment(SaleRequest("sale-1", "identification-1", Money(125_050, Currency.UYU)), 1_800_000_000L)

    private fun store(prefs: SharedPreferences = preferences) =
        SharedPreferencesPendingPaymentStore(prefs, Dispatchers.Unconfined)

    @Test
    fun `an empty store has nothing pending`() {
        assertNull(store().pending.value)
    }

    @Test
    fun `a saved attempt is observable and survives a restart`() =
        runBlocking {
            val first = store()

            assertTrue(first.save(payment))
            assertEquals(payment, first.pending.value)
            assertEquals(payment, store().pending.value)
        }

    @Test
    fun `saving the same attempt again is allowed`() =
        runBlocking {
            val first = store()

            assertTrue(first.save(payment))
            assertTrue(first.save(payment.copy(createdAtEpochSeconds = 1_800_000_001L)))
            assertEquals(1_800_000_001L, store().pending.value?.createdAtEpochSeconds)
        }

    @Test
    fun `a second attempt is refused while one is unresolved`() =
        runBlocking {
            val first = store()
            val other = PendingPayment(SaleRequest("sale-2", "identification-2", Money(100, Currency.USD)), 1L)

            assertTrue(first.save(payment))
            assertFalse(first.save(other))
            assertEquals(payment, first.pending.value)
            assertEquals(payment, store().pending.value)
        }

    @Test
    fun `clearing the attempt removes it for good`() =
        runBlocking {
            val first = store()

            first.save(payment)

            assertTrue(first.clear("sale-1"))
            assertNull(first.pending.value)
            assertNull(store().pending.value)
            assertTrue(preferences.all.isEmpty())
        }

    @Test
    fun `clearing another request id leaves the attempt alone`() =
        runBlocking {
            val first = store()

            first.save(payment)

            assertFalse(first.clear("sale-other"))
            assertEquals(payment, first.pending.value)
            assertEquals(payment, store().pending.value)
        }

    @Test
    fun `clearing when nothing is pending succeeds without effect`() =
        runBlocking {
            assertTrue(store().clear("sale-1"))
        }

    @Test
    fun `a failed write is reported and keeps nothing pending`() =
        runBlocking {
            val failing = store(RefusingPreferences(preferences))

            assertFalse(failing.save(payment))
            assertNull(failing.pending.value)
            assertNull(store().pending.value)
        }

    @Test
    fun `a failed removal is reported and keeps the attempt`() =
        runBlocking {
            store().save(payment)

            val failing = store(RefusingPreferences(preferences))

            assertFalse(failing.clear("sale-1"))
            assertEquals(payment, failing.pending.value)
            assertEquals(payment, store().pending.value)
        }

    @Test
    fun `an unreadable record is dropped instead of crashing the start`() {
        preferences
            .edit()
            .putString("request_id", "sale-1")
            .putString("identification_request_id", "identification-1")
            .putLong("amount_minor", 500L)
            .putString("currency", "EUR")
            .putLong("created_at_epoch_seconds", 1L)
            .commit()

        assertNull(store().pending.value)
        assertFalse(preferences.contains("request_id"))
    }

    @Test
    fun `a record with a non-positive amount is dropped`() {
        preferences
            .edit()
            .putString("request_id", "sale-1")
            .putString("identification_request_id", "identification-1")
            .putLong("amount_minor", 0L)
            .putString("currency", "UYU")
            .putLong("created_at_epoch_seconds", 1L)
            .commit()

        assertNull(store().pending.value)
    }

    @Test
    fun `a partly written record is dropped`() {
        preferences.edit().putString("request_id", "sale-1").commit()

        assertNull(store().pending.value)
        assertFalse(preferences.contains("request_id"))
    }

    @Test
    fun `the file holds ids, the amount and a timestamp only`() =
        runBlocking {
            store().save(payment)

            assertEquals(
                setOf(
                    "request_id",
                    "identification_request_id",
                    "amount_minor",
                    "currency",
                    "created_at_epoch_seconds",
                ),
                preferences.all.keys,
            )
        }

    @Test
    fun `a pending payment needs a request id and a real timestamp`() {
        assertThrows(IllegalArgumentException::class.java) {
            PendingPayment(SaleRequest(" ", "identification-1", Money(1, Currency.UYU)), 1L)
        }
        assertThrows(IllegalArgumentException::class.java) {
            payment.copy(createdAtEpochSeconds = -1L)
        }
    }

    /** Behaves like [delegate] for reads but refuses every write, as a full or broken disk would. */
    private class RefusingPreferences(
        private val delegate: SharedPreferences,
    ) : SharedPreferences by delegate {
        override fun edit(): SharedPreferences.Editor = RefusingEditor(delegate.edit())
    }

    private class RefusingEditor(
        private val delegate: SharedPreferences.Editor,
    ) : SharedPreferences.Editor by delegate {
        override fun putString(
            key: String?,
            value: String?,
        ): SharedPreferences.Editor = this

        override fun putLong(
            key: String?,
            value: Long,
        ): SharedPreferences.Editor = this

        override fun clear(): SharedPreferences.Editor = this

        override fun commit(): Boolean = false
    }
}
