package com.pos.core.terminal

import com.pos.core.PayStatus
import com.pos.core.network.TransactionData
import com.pos.core.payment.Operation
import kotlinx.coroutines.Deferred

interface ITerminal {

    suspend fun pay(
        amount: Long,
        currency: String,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline : suspend(transData : TransactionData) -> TransactionData,
        emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null
    )

    suspend fun installment(
        amount: Long,
        currency: String,
        passport: String,
        paymentsCount: String,
        accountNumber: String,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline: suspend (transData: TransactionData) -> TransactionData,
        emvAppCallback: (suspend (applist: MutableList<String>) -> Int)?
    )

    suspend fun repayment(
        amount: Long,
        currency: String,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline : suspend(transData : TransactionData) -> TransactionData,
        emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null
    )

    suspend fun refund(
        amount : Long,
        currency : String,
        rrn : String,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline : suspend(transData : TransactionData) -> TransactionData,
        emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null
    )

    suspend fun cancelRefund(
        amount : Long, currency : String,
        rrn : String,
        trace: Int,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline : suspend(transData : TransactionData) -> TransactionData,
        emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null
    )

    suspend fun cancelPay(
        amount : Long,
        currency : String,
        rrn: String,
        trace: Int,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        goOnline : suspend(transData : TransactionData) -> TransactionData,
        emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null,
        isInstallment : Boolean? = false
    )


    fun getSerial() : String

    fun stopTrans()

    fun printReceipt(operation: Operation)

    fun incrementTransactionNumberAndGet(): Int
}