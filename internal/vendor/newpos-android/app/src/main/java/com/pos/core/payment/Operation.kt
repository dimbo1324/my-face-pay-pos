package com.pos.core.payment

import androidx.room.Entity
import androidx.room.PrimaryKey
import java.sql.Date
import java.text.SimpleDateFormat
import java.time.LocalDateTime
import java.time.OffsetDateTime

@Entity
data class Operation(
    @PrimaryKey var id: Long,
    var operation: Int,
    var terminalID: String,
    var merchantID: String,
    var currency: String,
    var currencyExponent : Int,
    var transDateTime: LocalDateTime,
    var transDateTimeHost: LocalDateTime? = null,
    var authCode: String? = null,
    var RRN: String? = null,
    var respCode: String? = null,
    var amount: Long,
    var card: String,
    var aid: String? = null,
    var cid: String? = null,
    var tsi: String? = null,
    var tvr: String? = null,
    var cvm : String? = null,
    var cryptogram : String? = null,
    var fee: Long = 0,
    var cardtype : Int = -1,
    var pintrans : Boolean = false,
    var isfallback : Boolean = false,
    var expdt : Int,
    var trace : Int,
    var isSuccess : Boolean = false,
    var isCancel : Boolean = false,
    var transHash : String? = null,
    var transHashLink : String? = null,
    var passport : String? = null,
    var numberOfPayments : String? = null,
    var accountNumber : String? = null
    )

@Entity
data class AutoCancel(
    @PrimaryKey var id: Long,
    var operation: Int,
    var terminalID: String,
    var merchantID: String,
    var currency: String,
    var transDateTime: LocalDateTime,
    var transDateTimeHost: LocalDateTime? = null,
    var respCode: String? = null,
    var amount: Long,
    var card: String,
    var fee: Long = 0,
    var cardtype : Int = -1,
    var pintrans : Boolean = false,
    var isfallback : Boolean = false,
    var expdt : Int,
    var trace : Int
)


enum class OperationType {
    PURCHASE,
    REFUND,
    KEY_REQUEST,
    TID_CHECK,
    RATE_REQUEST,
    INSTALLMENT,
    REPAYMENT
}

val MAGNETIC_CARD = 1
val ICC_CARD = 2
val CONTACTLESS_CARD = 4
val MIFARE_CARD = 8