package com.pos.core


import android.content.Context
import com.pos.core.TMS.TMS
import com.pos.core.config.Config
import com.pos.core.config.ConfigUtils
import com.pos.core.config.Currency
import com.pos.core.crypto.ICrypto
import com.pos.core.logger.Logger
import com.pos.core.network.IFormatter
import com.pos.core.network.Network
import com.pos.core.network.TransactionData
import com.pos.core.payment.*
import com.pos.core.terminal.ITerminal
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketAddress
import javax.inject.Inject
import javax.inject.Singleton


@Singleton
class TerminalCore @Inject constructor(
    private val _context: Context,
    private val _log: Logger,
    private val _confUtils: ConfigUtils,
    private val _network : Network,
    private val _formatter : IFormatter,
    private val _terminal : ITerminal,
    private val _operationDB: OperationDatabase,
    private val _crypto : ICrypto,
    private val _tms : TMS
) {



    init{
        _log.setTMS(_tms)
        _log.writeLog("Core Init Start")

    }

    fun tmsLogin(login: String, password: String) : Boolean{
        return _tms.login(login,password)
    }

    fun tmsCheckAdmin(password: String) : Boolean {
        return _tms.checkAdminPassword(password)
    }

    fun tmsCheckOper(password: String) : Boolean {
        return _tms.checkOperPassword(password)
    }

    fun getConfig() : Config{
        return _confUtils.readConfig()
    }

    fun saveConfig(config: Config){
        _confUtils.saveConfig(config)
    }

    fun stopTrans(){
        _terminal.stopTrans()
    }

    fun saveMasterKey(key : String){
        _crypto.saveMasterKey(key)
    }

    fun savePinKey(key : String){
        _crypto.savePinKey(key)
    }

    fun saveMacKey(key : String){
        _crypto.saveMacKey(key)
    }

    suspend fun receiveLogo() : Boolean = _tms.receiveLogo()

    fun getMKkcv() : String = _crypto.getMasterKeyKCV()

    fun getPINkcv() : String = _crypto.getPinKeyKCV()

    fun getMACkcv() : String = _crypto.getMacKeyKCV()

    fun getENCkcv() : String = _crypto.getEncKeyKCV()

    fun getKLKkcv() : String = _crypto.getKlkKeyKCV()


    private suspend fun checkAndMakeAutoCancel(
        statusCallback: suspend (status: PayStatus, text: String) -> Unit
    ): Boolean {
        _log.writeLog("checkAndMakeAutoCancel")

        if (_operationDB.operationDao().hasAutoCancel() == 0) return true

        statusCallback(PayStatus.PROCESSING, "Making auto-cancel...")
        _log.writeLog("We have uncompleted auto-cancel")

        val config = getConfig()
        val autoCancel = _operationDB.operationDao().getAutoCancel()

        val operationType = OperationType.values()[autoCancel.operation]

        val transData = TransactionData(
            cardtype = autoCancel.cardtype,
            pintrans = autoCancel.pintrans,
            isfallback = autoCancel.isfallback,
            cancel = true,
            stan = autoCancel.trace,
            tid = autoCancel.terminalID,
            mid = autoCancel.merchantID,
            pan = autoCancel.card,
            amount = autoCancel.amount,
            expdt = autoCancel.expdt,
            currencycode = config.currencies?.find { it.currencyName == autoCancel.currency }?.currencyCode ?: 0,
            respcode = autoCancel.respCode ?: ""
        )

        val respData = sendOnlineRequest(
            operationType = operationType,
            transData = transData,
            auditPrefix = "SYSTEM",
            extraInfo = "AutoCancel: trace=${autoCancel.trace}"
        )

        return if (respData.isSuccess) {
            _log.writeLog("Auto-cancel successful done.")
            _operationDB.operationDao().deleteAutoCancel()
            true
        } else {
            _log.writeLog("Auto-cancel not completed (resp : ${respData.respcode})")
            false
        }
    }

    suspend fun refund(amount : Long, currency : String, rrn : String, statusCallback: suspend (status: PayStatus, text: String) -> Unit, emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null){
        if(!checkAndMakeAutoCancel(statusCallback)){
           _log.writeLog("Auto-cancel not complete. Can't continue")
           statusCallback(PayStatus.ERROR, "Auto-cancel not complete. Can't continue")
           return
       }

        _log.writeAudit(null,"MANAGER","REFUND -> Amount: $amount, Currency: $currency, RRN: $rrn (started)")

        _terminal.refund(amount, currency, rrn, statusCallback, goOnline = { transData ->
            sendOnlineRequest(OperationType.REFUND, transData, "MANAGER", "Amount: $amount, Currency: $currency, RRN: $rrn")
        }, emvAppCallback)
    }
    suspend fun cancelRefund(amount : Long, currency : String, rrn : String, trace : Int, statusCallback: suspend (status: PayStatus, text: String) -> Unit, emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null) {
        if(!checkAndMakeAutoCancel(statusCallback)){
            _log.writeLog("Auto-cancel not complete. Can't continue")
            statusCallback(PayStatus.ERROR, "Auto-cancel not complete. Can't continue")
            return
        }

        _log.writeAudit(null,"MANAGER","REFUND(cancel) -> Amount: $amount, Currency: $currency, RRN: $rrn (started)")
        _terminal.cancelRefund(amount, currency, rrn, trace, statusCallback, goOnline = { transData ->
            sendOnlineRequest(OperationType.PURCHASE, transData, "MANAGER", "CANCEL REFUND: Amount: $amount, Currency: $currency, RRN: $rrn")
        }, emvAppCallback)
    }

    suspend fun cancelPay(amount : Long, currency : String,rrn: String, trace: Int, statusCallback: suspend (status: PayStatus, text: String) -> Unit, emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null) {
        if(!checkAndMakeAutoCancel(statusCallback)){
            _log.writeLog("Auto-cancel not complete. Can't continue")
            statusCallback(PayStatus.ERROR, "Auto-cancel not complete. Can't continue")
            return
        }

        _log.writeAudit(null,"MANAGER","PAY(cancel) -> Amount: $amount, Currency: $currency, RRN: $rrn (started)")
        _terminal.cancelPay(amount, currency, rrn, trace, statusCallback, goOnline = { transData ->
            sendOnlineRequest(OperationType.PURCHASE, transData, "MANAGER", "CANCEL PAY: Amount: $amount, Currency: $currency, RRN: $rrn")
        }, emvAppCallback)
    }

    suspend fun cancelInstallment(amount : Long, currency : String,rrn: String, trace: Int, statusCallback: suspend (status: PayStatus, text: String) -> Unit, emvAppCallback : (suspend (applist: MutableList<String>) -> Int)?=null) {
        if(!checkAndMakeAutoCancel(statusCallback)){
            _log.writeLog("Auto-cancel not complete. Can't continue")
            statusCallback(PayStatus.ERROR, "Auto-cancel not complete. Can't continue")
            return
        }

        _log.writeAudit(null,"MANAGER","INSTALLMENT(cancel) -> Amount: $amount, Currency: $currency, RRN: $rrn (started)")
        _terminal.cancelPay(amount, currency, rrn, trace, statusCallback, goOnline = { transData ->
            sendOnlineRequest(OperationType.INSTALLMENT, transData, "MANAGER", "CANCEL INSTALLMENT: Amount: $amount, Currency: $currency, RRN: $rrn")
        }, emvAppCallback)
    }

    suspend fun pay(amount: Long, currency: String, statusCallback: suspend (status: PayStatus, text: String) -> Unit, emvAppCallback: (suspend (applist: MutableList<String>) -> Int)? =null) {
        if(!checkAndMakeAutoCancel(statusCallback)){
            _log.writeLog("Auto-cancel not complete. Can't continue")
            statusCallback(PayStatus.ERROR, "Auto-cancel not complete. Can't continue")
            return
        }
        _log.writeAudit(null,"USER","PAY -> Amount: $amount, Currency: $currency (started)")
        _terminal.pay(amount, currency, statusCallback, goOnline = { transData ->
            sendOnlineRequest(OperationType.PURCHASE, transData, "USER", "Amount: $amount, Currency: $currency")
        }, emvAppCallback)

    }


    suspend fun installment(
        amount: Long,
        currency: String,
        passport: String,
        paymentsCount: String,
        accountNumber: String,
        statusCallback: suspend (status: PayStatus, text: String) -> Unit,
        emvAppCallback: (suspend (applist: MutableList<String>) -> Int)? = null
    ) {
        if (!checkAndMakeAutoCancel(statusCallback)) {
            _log.writeLog("Auto-cancel not complete. Can't continue")
            statusCallback(PayStatus.ERROR, "Auto-cancel not complete. Can't continue")
            return
        }

        _log.writeAudit(null, "MANAGER", "INSTALLMENT -> Amount: $amount, Currency: $currency (started)")

        _terminal.installment(amount, currency,passport, paymentsCount, accountNumber, statusCallback, goOnline = { transData ->
                transData.passport = passport
                transData.paymentsCount = paymentsCount
                transData.accountNumber = accountNumber

                val respData = sendOnlineRequest(
                    OperationType.INSTALLMENT,
                    transData,
                    "MANAGER",
                    "INSTALLMENT: Amount: $amount, Currency: $currency"
                )

                respData.passport = passport
                respData.paymentsCount = paymentsCount
                respData.accountNumber = accountNumber

                respData
            },
            emvAppCallback = emvAppCallback
        )
    }



    suspend fun repayment(amount: Long, currency: String, paymentsCount: String, accountNumber: String, statusCallback: suspend (status: PayStatus, text: String) -> Unit, emvAppCallback: (suspend (applist: MutableList<String>) -> Int)? =null) {
        if(!checkAndMakeAutoCancel(statusCallback)){
            _log.writeLog("Auto-cancel not complete. Can't continue")
            statusCallback(PayStatus.ERROR, "Auto-cancel not complete. Can't continue")
            return
        }
        _log.writeAudit(null,"MANAGER","REPAYMENT -> Amount: $amount, Currency: $currency (started)")
        _terminal.repayment(amount, currency, statusCallback, goOnline = { transData ->
            transData.paymentsCount = paymentsCount
            transData.accountNumber = accountNumber

            val respData = sendOnlineRequest(OperationType.REPAYMENT, transData, "MANAGER", "REPAYMENT: Amount: $amount, Currency: $currency")


            respData.paymentsCount = paymentsCount
            respData.accountNumber = accountNumber

            respData
        }, emvAppCallback)

    }


    suspend fun keysLoad(statusCallback: suspend (text: String?, isAlert: Boolean) -> Unit) {
        _log.writeLog("keysLoad")
        _log.writeAudit(null, "ADMIN", "Load keys request")
        statusCallback("Loading Keys...", false)

        val config = getConfig()
        val kcv = _crypto.getMasterKeyKCV()

        val respData = sendOnlineRequest(
            OperationType.KEY_REQUEST,
            TransactionData(
                KLK_KCV = kcv,
                stan = _terminal.incrementTransactionNumberAndGet(),
                tid = config.terminal?.TerminalID ?: ""
            ),
            auditPrefix = "ADMIN"
        )

        val mac = respData.MAC_KEY
        val pin = respData.PIN_KEY
        val enc = respData.ENC_KEY
        val klk = respData.KLK_KEY

        var rc = _crypto.saveKlkKey(klk)
        var warning = ""
        if (rc != 0) {
            statusCallback("Key load failure. KLK Key save error $rc", true)
            return
        }
        if (mac != "") {
            rc = _crypto.saveMacKey(mac)
            if (rc != 0) {
                statusCallback("Key load failure. MAC Key save error $rc", true)
                return
            }
        } else {
            _log.writeLog("Warning. No MAC Key!")
            warning += "\nWARNING: NO MAC KEY"
        }
        rc = _crypto.savePinKey(pin)
        if (rc != 0) {
            statusCallback("Key load failure. PIN Key save error $rc", true)
            return
        }
        if (enc != "") {
            rc = _crypto.saveEncKey(enc)
            if (rc != 0) {
                statusCallback("Key load failure. ENC Key save error $rc", true)
                return
            }
        } else {
            _log.writeLog("Warning. No ENC Key!")
            warning += "\nWARNING: NO ENC KEY"
        }

        _log.writeAudit(null, "ADMIN", "Key load Success $warning")
        statusCallback("Key load Success $warning", true)
    }


    fun getContext() : Context{
        return _context
    }

    fun getLogger() : Logger{
        return _log
    }

    fun getCurrencyList() : List<Currency> {
        _log.writeLog("getCurrencyList")
        val config = getConfig()
        return config.currencies ?: listOf()
    }

    suspend fun getOperations() : List<Operation>{
        _log.writeLog("getOperations")
        val operations = _operationDB.operationDao().getOperationAll()
        return operations.toList()
    }

    suspend fun getOperationByRRN(rrn: String): Operation? {
        _log.writeLog("getOperationByRRN")
        return _operationDB.operationDao().getOperationByRRN(rrn)
    }

    suspend fun printReciept(id : Long){
        _log.writeLog("printReciept [$id]")
        _terminal.printReceipt(_operationDB.operationDao().getOperationById(id))
    }

    suspend fun clearHistory(statusCallback: suspend (text: String?, isAlert: Boolean) -> Unit){
        _log.writeLog("clearHistory")
        statusCallback("Clearing History...", false)
        _operationDB.operationDao().deleteOperationAll()
        _log.writeAudit(null,"ADMIN","Clear history")
        statusCallback("Transaction history has been cleared", true)
    }

    suspend fun clearCache(statusCallback: suspend (text: String?, isAlert: Boolean) -> Unit){
        _log.writeLog("clearHistory")
        statusCallback("Clearing Cache...", false)
        _operationDB.operationDao().deleteAutoCancel()
        _log.writeAudit(null,"ADMIN","Clear cache")
        statusCallback("Transaction cache has been cleared", true)
    }

    suspend fun checkConnection(statusCallback: suspend (text: String?, isAlert: Boolean) -> Unit) {
        _log.writeLog("checkConnection")
        _log.writeAudit(null, "ADMIN", "Check connection")
        val config = getConfig()

        withContext(Dispatchers.IO) {
            withContext(Dispatchers.Main) {
                statusCallback("Check Connection...", false)
            }

            val exists = try {
                val sockaddr: SocketAddress = InetSocketAddress(
                    config.general?.transHostIp,
                    config.general?.transHostPort ?: 0
                )
                val sock = Socket()
                sock.connect(sockaddr, 2000)
                true
            } catch (_: Exception) {
                false
            }

            if (!exists) {
                withContext(Dispatchers.Main) {
                    statusCallback("[FAIL]Connection Failed", true)
                }
                return@withContext
            }

            val respData = sendOnlineRequest(
                OperationType.TID_CHECK,
                TransactionData(tid = config.terminal?.TerminalID ?: "")
            )

            withContext(Dispatchers.Main) {
                when {
                    respData.isSuccess ->
                        statusCallback("[SUCCESS]Connection Success", true)
                    else ->
                        statusCallback("[WARNING]Connection Success but TID not registered on host", true)
                }
            }
        }
    }

    suspend fun receiveConfig(statusCallback: suspend (text: String?, isAlert: Boolean) -> Unit){
        _log.writeAudit(null,"ADMIN","Receive config request")
        withContext(Dispatchers.IO) {
            withContext(Dispatchers.Main) { statusCallback("Config request from TMS...", false) }
            if(_tms.receiveConfig()){
                withContext(Dispatchers.Main) {statusCallback("[SUCCESS] Config successful received from TMS ", true)}
            }else{
                withContext(Dispatchers.Main) {statusCallback("[FAIL] Config not received", true)}
            }
        }
    }

    suspend fun renewCert(statusCallback: suspend (text: String?, isAlert: Boolean) -> Unit){
        _log.writeAudit(null,"ADMIN","new SSL certificate request")
        withContext(Dispatchers.IO) {
            withContext(Dispatchers.Main) { statusCallback("Trying to get new SSL certificate...", false) }
            if(_tms.renewCert()){
                withContext(Dispatchers.Main) {statusCallback("[SUCCESS] New SSL certificate saved", true)}
            }else{
                withContext(Dispatchers.Main) {statusCallback("[FAIL] New SSL certificate not received", true)}
            }
        }
    }

    suspend fun getFinalAmount(amount: Long, currency: String, exchangeCurrency: String): Pair<Long, String> {
        _log.writeLog("getFinalAmount")
        val config = getConfig()

        val currFrom = config.currencies?.find { it.currencyName == currency }?.currencyCode
        val currTo = config.currencies?.find { it.currencyName == exchangeCurrency }?.currencyCode

        if (currFrom == null || currTo == null) {
            _log.writeLog("Currency code not found for conversion: $currency → $exchangeCurrency")
            return Pair(-1, "0.0")
        }

        _log.writeLog("Trying to exchange [AMT: $amount  FROM: $currFrom  TO: $currTo]")

        val respData = sendOnlineRequest(
            OperationType.RATE_REQUEST,
            TransactionData(
                amount = amount,
                currencycode = currFrom,
                currencycodeExchange = currTo,
                tid = config.terminal?.TerminalID ?: ""
            ),
            auditPrefix = "USER",
            extraInfo = "Rate Request: $currency → $exchangeCurrency"
        )

        return if (respData.isSuccess && respData.amountExchange.toInt() != 0) {
            Pair(respData.amountExchange, respData.ratio)
        } else {
            _log.writeLog("Rate request not success or exchange amount == 0")
            Pair(-1, "0.0")
        }
    }

    private suspend fun sendOnlineRequest(
        operationType: OperationType,
        transData: TransactionData,
        auditPrefix: String? = null,
        extraInfo: String = ""
    ): TransactionData {
        if (auditPrefix != null) {
            _log.writeAudit(null, auditPrefix, "$operationType $extraInfo (go online)")
        }

        val respData = TransactionData()
        val outmsg = _formatter.formatOutgoing(operationType, transData)

        _log.writeLog("MSG: $outmsg")

        if (outmsg != null) {
            val resp = _network.sendRequest(outmsg.toBits().toByteArray()).toHex()
            _log.writeLog("RESPONSE: $resp")
            if (resp.isNotEmpty()) {
                val rc = _formatter.formatIncoming(respData, resp)
                if (rc == -1) {
                    _log.writeLog("Response - ERROR")
                    respData.respcode = "Z3"
                }
            } else {
                _log.writeLog("Response - ERROR")
                respData.respcode = "Z2"
            }
        } else {
            _log.writeLog("Nothing to send - ERROR")
            respData.respcode = "Z1"
        }

        if (auditPrefix != null) {
            _log.writeAudit(null, auditPrefix, "$operationType $extraInfo (response: ${respData.respcode})")
        }

        return respData
    }

}

enum class PayStatus {
    WAIT_FOR_CARD,
    PROCESSING,
    ERROR,
    SUCCESS,
}