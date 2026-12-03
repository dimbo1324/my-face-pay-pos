package com.pos.core.network.formatters

import com.pos.core.logger.Logger
import com.pos.core.network.IFormatter
import com.pos.core.network.TransactionData
import com.pos.core.payment.*
import com.pos.core.*
import com.pos.core.config.Config
import com.pos.core.config.ConfigUtils
import com.pos.core.crypto.ICrypto
import com.pos.core.crypto.SecureISO
import java.text.SimpleDateFormat
import java.util.*
import kotlin.math.roundToLong

class MTR(val _log: Logger, val _crypto : ICrypto, val _secureISO : SecureISO, val _config : ConfigUtils) : IFormatter {


    private var fld47 = Field47()

    private val SUCCESS_RESP_CODE = "000"
    override fun formatIncoming(
        transData: TransactionData,
        messageIn: String
    ): Int {
        _log.writeLog("formatIncoming[MTR]")

        val config = _config.readConfig()

        val message = _secureISO.decodeMessage(messageIn)

        var offset : Int = 0
        var bitmap: BitSet
        var bitmaplen : Int = 16
        var fieldLength : Int = 0

        var amountStr : String = ""
        var amountStrExchange : String = ""

        try {
            with(transData){
            //MTI
            mti = message.substring(offset, 8).fromHex().toInt()
            offset += 8
            _log.writeLog("MTI:${mti}")
            //BITMAP
            if (isbitset(message.substring(offset, offset + 2).toBits(), 1)) bitmaplen *= 2
            bitmap = message.substring(offset, offset + bitmaplen).toBits()
            offset += bitmaplen
            printbits(bitmap)
            //FIELDS
            for (i in 2..bitmaplen * 4) {
                if (!isbitset(bitmap, i)) continue

                when (i) {
                    2 -> {
                        fieldLength = message.substring(offset, offset + 4).fromHex().toInt()
                        offset += 4
                        if (fieldLength > 20) {
                            _log.writeLog("Field 2 length error")
                            return -1
                        }
                        pan = message.substring(offset, offset + fieldLength*2).fromHex()
                        offset += fieldLength*2
                        _log.writeLog("bit=2,len=${pan.length.toString()},value='************${pan.takeLast(4)}' ")
                    }
                    3 -> {
                        processingCode = message.substring(offset, offset + 12).fromHex()
                        offset += 12
                        _log.writeLog("bit=3,len=6,value='$processingCode' ")
                    }
                    4 -> {
                        fieldLength = message.substring(offset, offset + 4).fromHex().toInt()
                        offset += 4
                        if (fieldLength > 22) {
                            _log.writeLog( "Field 4 length error")
                            return -1
                        }
                        amountStr = message.substring(offset, offset + fieldLength*2).fromHex()
                        offset += fieldLength*2
                        _log.writeLog("bit=4,len=${amountStr.length.toString()},value='$amountStr' ")
                    }
                    6 -> {
                        fieldLength = message.substring(offset, offset + 4).fromHex().toInt()
                        offset += 4
                        if (fieldLength > 22) {
                            _log.writeLog( "Field 6 length error")
                            return -1
                        }
                        amountStrExchange = message.substring(offset, offset + fieldLength*2).fromHex()
                        offset += fieldLength*2
                        _log.writeLog("bit=6,len=${amountStrExchange.length.toString()},value='$amountStrExchange' ")
                    }
                    7 -> {
                        transdatetime = message.substring(offset, offset + 20).fromHex().toLong()
                        offset += 20
                        _log.writeLog("bit=7,len=10,value='${transdatetime.toString().padStart(10, '0')}' ")
                    }
                    10 -> {
                        fieldLength = message.substring(offset, offset + 4).fromHex().toInt()
                        offset += 4
                        if (fieldLength > 22) {
                            _log.writeLog( "Field 10 length error")
                            return -1
                        }
                        ratio = message.substring(offset, offset + fieldLength*2).fromHex()
                        offset += fieldLength*2
                        _log.writeLog("bit=10,len=${ratio.length.toString()},value='$ratio' ")

                    }
                    11 -> {
                        stan = message.substring(offset, offset + 12).fromHex().toInt()
                        offset += 12
                        _log.writeLog("bit=11,len=6,value='${stan.toString().padStart(6, '0')}' ")
                    }
                    12 -> {
                        localtransdate = message.substring(offset, offset + 12).fromHex().toInt()
                        offset += 12
                        localtranstime = message.substring(offset, offset + 12).fromHex().toInt()
                        offset += 12
                        _log.writeLog("bit=12,len=12,value='${localtransdate.toString().padStart(6, '0')}${localtranstime.toString().padStart(6, '0')}' ")
                    }
                    13 -> {
                        localtransdate = message.substring(offset, offset + 8).fromHex().toInt()
                        offset += 8
                        _log.writeLog("bit=13,len=4,value='${localtransdate.toString().padStart(4, '0')}' ")
                    }
                    23 -> {
                        cardseqnum = message.substring(offset, offset + 8).fromHex().toInt()
                        offset += 8
                        _log.writeLog("bit=23,len=3,value='${cardseqnum.toString().padStart(3, '0')}' ")
                    }
                    24 -> {
                        functioncode = message.substring(offset, offset + 8).fromHex().toInt()
                        offset += 8
                        _log.writeLog("bit=24,len=3,value='${functioncode.toString().padStart(3, '0')}' ")
                    }
                    28 -> {
                        amounttransfee = message.substring(offset, offset + 36).fromHex().toLong()
                        offset += 36
                        _log.writeLog("bit=24,len=9,value='${amounttransfee.toString().padStart(9, '0')}' ")
                    }
                    32 -> {
                        fieldLength = message.substring(offset, offset + 2).toInt()
                        offset += 2
                        if (fieldLength > 22) {
                            _log.writeLog( "Field 32 length error")
                            return -1
                        }
                        acquirerid = message.substring(offset, offset + fieldLength*2)
                        offset += fieldLength*2
                        _log.writeLog("bit=32,len=${acquirerid.length.toString()},value='$acquirerid' ")
                    }
                    37 -> {
                        refnum = message.substring(offset, offset + 24).fromHex()
                        offset += 24
                        _log.writeLog( "bit=37,len=12,value='$refnum' ")
                    }
                    38 -> {
                        authcode = message.substring(offset, offset + 12).fromHex()
                        offset += 12
                        _log.writeLog("bit=38,len=6,value='$authcode' ")
                    }
                    39 -> {
                        respcode = message.substring(offset, offset + 6).fromHex()
                        offset += 6
                        _log.writeLog( "bit=39,len=2,value='$respcode' ")
                    }
                    41 -> {
                        tid = message.substring(offset, offset + 16).fromHex()
                        offset += 16
                        _log.writeLog( "bit=41,len=8,value='$tid' ")
                    }
                    42 -> {
                        mid = message.substring(offset, offset + 30).fromHex()
                        offset += 30
                        _log.writeLog( "bit=42,len=15,value='$mid' ")
                    }
                    43 -> {
                        termname = message.substring(offset, offset + 80).fromHex()
                        offset += 80
                        _log.writeLog( "bit=43,len=40,value='$termname' ")
                    }
                    47 -> {
                        fieldLength = message.substring(offset, offset + 6).fromHex().toInt() * 2
                        offset += 6
                        if (fieldLength > 1024 * 4) {
                            _log.writeLog("Field 47 length error")
                            return -1
                        }
                        val f48raw = message.substring(offset, offset + fieldLength)
                        offset += fieldLength
                        _log.writeLog("bit=47,len=${f48raw.length.toString()},value='$f48raw' ")
                        parse47(f48raw)
                    }
                    49 -> {
                        currencycode = message.substring(offset, offset + 6).fromHex().toInt()
                        offset += 6
                        _log.writeLog("bit=49,len=3,value='${currencycode.toString()}' ")
                    }
                    51 -> {
                        currencycodeExchange = message.substring(offset, offset + 6).fromHex().toInt()
                        offset += 6
                        _log.writeLog("bit=51,len=3,value='${currencycodeExchange.toString()}' ")
                    }
                    55 -> {
                        fieldLength = message.substring(offset, offset + 4).toInt() * 2
                        offset += 4
                        if (fieldLength > 1024) {
                            _log.writeLog( "Field 55 length error")
                            return -1
                        }
                        iccdata = message.substring(offset, offset + fieldLength)
                        offset += fieldLength
                        _log.writeLog("bit=55,len=${iccdata.length.toString()},value='$iccdata' ")
                    }
                    64 -> {
                        macdata = message.substring(offset, offset + 16)
                        checkmacdata = _crypto.calculateMac(message.substring(0, offset))
                        offset += 16
                        _log.writeLog( "bit=64,len=8,value='$macdata' ")
                    }
                    else -> {
                        _log.writeLog( "Field $i not supported")
                        return -1
                    }
                }
            }

                if(amountStr != ""){
                    amount = try {
                        val exponent =
                            config.currencies?.find { it.currencyCode == currencycode }?.transCurrencyExponent
                                ?: 1
                        (amountStr.toDouble() * exponent).roundToLong()
                    }catch(e : Exception){
                        _log.writeLog("Can't convert Currency [${e.localizedMessage}]")
                        0
                    }
                }

                if(amountStrExchange != ""){
                    amountExchange = try {
                        val exponent =
                            config.currencies?.find { it.currencyCode == currencycodeExchange }?.transCurrencyExponent
                                ?: 1
                        (amountStrExchange.toDouble() * exponent).roundToLong()
                    }catch(e : Exception){
                        _log.writeLog("Can't convert Currency [${e.localizedMessage}]")
                        0
                    }
                }


            if (mti == 410 || mti == 430 || mti == 411 || mti == 431) cancel = true
            when (processingCode) {
                "000000" -> {
                    transtype = OperationType.PURCHASE.ordinal
                }
                "200000" -> {
                    transtype = OperationType.REFUND.ordinal
                }
                "960000" -> {
                    transtype = OperationType.KEY_REQUEST.ordinal
                }
                "980000" -> {
                    transtype = OperationType.RATE_REQUEST.ordinal
                }
                "990000" -> {
                    transtype = OperationType.TID_CHECK.ordinal
                }
                "170000" -> {
                    transtype = OperationType.INSTALLMENT.ordinal
                }
                "210000" -> {
                    transtype = OperationType.REPAYMENT.ordinal
                }
            }

                fld47.key.forEach{
                    when(it.key_type){
                        "TPK"->PIN_KEY = it.key_block
                        "TAK"->MAC_KEY = it.key_block
                        "TDK"->ENC_KEY = it.key_block
                        "KLK"->KLK_KEY = it.key_block
                    }
                }

                if(fld47.transHash != null){
                    transData.transHash = fld47.transHash!!
                }
                if(fld47.transHashLink != null){
                    transData.transHashLink = fld47.transHashLink!!
                }


                if(respcode == SUCCESS_RESP_CODE){
                    isSuccess = true
                }


                if(transtype != OperationType.KEY_REQUEST.ordinal && transtype != OperationType.TID_CHECK.ordinal) {
                    _log.writeLog("Checking MAC...")
                    if (macdata != checkmacdata) {
                        _log.writeLog("MAC Check failure ( '$macdata' : '$checkmacdata' )")
                        return -1
                    } else {
                        _log.writeLog("MAC OK")
                    }
                }

            }
            return message.length
        }catch (e: Exception){
            _log.writeLog("Can't format message")
            return -1
        }
    }

    override fun formatOutgoing(
        type: OperationType,
        transData: TransactionData,
    ): String? {
        _log.writeLog("formatOutgoing[MTR]")

        val config = _config.readConfig()

        fld47 = Field47()

        var outmsg: String = ""
        var bitmap: BitSet
        var bitmaplen : Int = 16

        with(transData){

        entrymode = if (cardtype != MAGNETIC_CARD){
            if(cardtype == CONTACTLESS_CARD){
                72
            } else{
                52
            }
        } else {
            82
        }
        if(isfallback)entrymode = 82
        if(pintrans)entrymode -= 1

        when (type) {
            OperationType.TID_CHECK ->{
                _log.writeLog("Prepare TID Check Request")
                mti = 800
                bitmap = setbits(3,41)
                processingCode = "990000"

                if(tid == "" || tid.length != 8){
                    _log.writeLog( "TID should be set with length 8")
                    return ""
                }

            }
            OperationType.RATE_REQUEST ->{
                _log.writeLog("Prepare Rate Request")
                mti = 800
                bitmap = setbits(3,4,41,49,51,64)
                processingCode = "980000"

                if(tid == "" || tid.length != 8){
                    _log.writeLog( "TID should be set with length 8")
                    return ""
                }

            }
            OperationType.KEY_REQUEST -> {
                _log.writeLog("Prepare Key Request")
                mti = 800
                bitmap = setbits(3,7,11,41,47)
                processingCode = "960000"

                if(stan <= 0){
                    _log.writeLog( "STAN should be greater than zero")
                    return ""
                }
                if(tid == "" || tid.length != 8){
                    _log.writeLog( "TID should be set with length 8")
                    return ""
                }


                if(KLK_KCV == ""){
                    _log.writeLog("No KLK KCV")
                    return ""
                }

                fld47.key[0].key_type = "KLK"
                fld47.key[0].kcv = KLK_KCV


            }
            OperationType.PURCHASE ->{
                _log.writeLog( "Prepare Purchase Request")
                mti = 200
                processingCode = "000000"
                poscondcode = 0
                bitmap = setbits(2,3,4,7,11,22,25,41,49,64)

                if (pan == "" || pan.length > 19){
                    _log.writeLog( "PAN should be set with length less or equal 19")
                    return null
                }
                if (amount <= 0){
                    _log.writeLog( "Zero amount not allowed for purchase")
                    return null
                }
                if(stan <= 0){
                    _log.writeLog( "STAN should be greater than zero")
                    return null
                }

                if(tid == "" || tid.length != 8){
                    _log.writeLog( "TID should be set with length 8")
                    return null
                }
                if(currencycode <= 0 || currencycode > 999 ){
                    _log.writeLog( "Wrong Currency Code")
                    return null
                }
                if(expdt <= 0 || expdt > 9999){
                    _log.writeLog( "Wrong Expiration Date. Field has been skipped")
                }else{
                    bitmap += setbits(14)
                }
                if(countrycode > 0){
                    if(countrycode > 999){
                        _log.writeLog( "Wrong Country Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(19)
                    }
                }
                if(cardseqnum > 0){
                    if(cardseqnum > 999){
                        _log.writeLog( "Wrong Card Sequence Number Length. Field has been skipped")
                    }else{
                        //bitmap += setbits(23)
                    }
                }
                if(pincaptcode > 0){
                    if(pincaptcode > 99){
                        _log.writeLog( "Wrong Pin Capture Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(26)
                    }
                }
                if(acquirerid != ""){
                    if(acquirerid.length > 11){
                        _log.writeLog( "Wrong Acquirer ID Length. Field has been skipped")
                    }else{
                        bitmap += setbits(32)
                    }
                }
                if(track2 != ""){
                    if(track2.length > 37){
                        _log.writeLog( "Wrong Track2 Length. Field has been skipped")
                    }else{
                        bitmap += setbits(35)
                    }
                }
                if(mid != ""){
                    if(mid.length > 15){
                        _log.writeLog( "Wrong Terminal ID Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(42)
                    }
                }
                if(termname != ""){
                    if(termname.length > 40){
                        _log.writeLog( "Wrong Terminal Location/Name Length. Field has been skipped")
                    }else{
                        bitmap += setbits(43)
                    }
                }
                if(track1 != ""){
                    if(track1.length > 75){
                        _log.writeLog( "Wrong Track1 Length. Field has been skipped")
                    }else{
                        bitmap += setbits(45)
                    }
                }
                if(pin != ""){
                    if(pin.length != 16){
                        _log.writeLog( "Wrong Pinblock Length. Field has been skipped")
                    }else{
                        bitmap += setbits(52)
                    }
                }
                if(iccdata != ""){
                    if(iccdata.length > 1024 || iccdata.length % 2 != 0){
                        _log.writeLog( "Wrong ICC Data Length. Field has been skipped")
                    }else if(!isHexadecimal(iccdata)) {
                        _log.writeLog( "ICC Data Not Hexademical. Field has been skipped")
                    }else{
                        bitmap += setbits(55)
                    }
                }

                if(cancel){
                    mti = 400
                    if(repeat)mti = 400

                    functioncode = 400

                    if(refnum == ""){
                        if(authcode == "") {
                            _log.writeLog( "No RRN and AUTHCODE - possible auto-cancel")
                            mti=400
                            if(repeat)mti=400
                            functioncode = 400
                        }else{
                            bitmap +=setbits(38)
                        }
                    }else{
                        bitmap +=setbits(37)
                    }

                    bitmap += setbits(24,39)
                    bitmap -= setbits(55)


                    respcode = "17"
                }



            }
            OperationType.INSTALLMENT ->{
                _log.writeLog( "Prepare Installment Request")
                mti = 200
                processingCode = "170000"
                poscondcode = 0

                fld47.passport = transData.passport
                fld47.paymentsCount = transData.paymentsCount
                fld47.accountNumner = transData.accountNumber

                bitmap = setbits(2,3,4,7,11,22,25,41,47,49,64)

                if (pan == "" || pan.length > 19){
                    _log.writeLog( "PAN should be set with length less or equal 19")
                    return null
                }
                if (amount <= 0){
                    _log.writeLog( "Zero amount not allowed for purchase")
                    return null
                }
                if(stan <= 0){
                    _log.writeLog( "STAN should be greater than zero")
                    return null
                }

                if(tid == "" || tid.length != 8){
                    _log.writeLog( "TID should be set with length 8")
                    return null
                }
                if(currencycode <= 0 || currencycode > 999 ){
                    _log.writeLog( "Wrong Currency Code")
                    return null
                }
                if(expdt <= 0 || expdt > 9999){
                    _log.writeLog( "Wrong Expiration Date. Field has been skipped")
                }else{
                    bitmap += setbits(14)
                }
                if(countrycode > 0){
                    if(countrycode > 999){
                        _log.writeLog( "Wrong Country Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(19)
                    }
                }
                if(cardseqnum > 0){
                    if(cardseqnum > 999){
                        _log.writeLog( "Wrong Card Sequence Number Length. Field has been skipped")
                    }else{
                        //bitmap += setbits(23)
                    }
                }
                if(pincaptcode > 0){
                    if(pincaptcode > 99){
                        _log.writeLog( "Wrong Pin Capture Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(26)
                    }
                }
                if(acquirerid != ""){
                    if(acquirerid.length > 11){
                        _log.writeLog( "Wrong Acquirer ID Length. Field has been skipped")
                    }else{
                        bitmap += setbits(32)
                    }
                }
                if(track2 != ""){
                    if(track2.length > 37){
                        _log.writeLog( "Wrong Track2 Length. Field has been skipped")
                    }else{
                        bitmap += setbits(35)
                    }
                }
                if(mid != ""){
                    if(mid.length > 15){
                        _log.writeLog( "Wrong Terminal ID Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(42)
                    }
                }
                if(termname != ""){
                    if(termname.length > 40){
                        _log.writeLog( "Wrong Terminal Location/Name Length. Field has been skipped")
                    }else{
                        bitmap += setbits(43)
                    }
                }
                if(track1 != ""){
                    if(track1.length > 75){
                        _log.writeLog( "Wrong Track1 Length. Field has been skipped")
                    }else{
                        bitmap += setbits(45)
                    }
                }
                if(pin != ""){
                    if(pin.length != 16){
                        _log.writeLog( "Wrong Pinblock Length. Field has been skipped")
                    }else{
                        bitmap += setbits(52)
                    }
                }
                if(iccdata != ""){
                    if(iccdata.length > 1024 || iccdata.length % 2 != 0){
                        _log.writeLog( "Wrong ICC Data Length. Field has been skipped")
                    }else if(!isHexadecimal(iccdata)) {
                        _log.writeLog( "ICC Data Not Hexademical. Field has been skipped")
                    }else{
                        bitmap += setbits(55)
                    }
                }

                if(cancel){
                    mti = 400
                    if(repeat)mti = 400

                    functioncode = 400

                    if(refnum == ""){
                        if(authcode == "") {
                            _log.writeLog( "No RRN and AUTHCODE - possible auto-cancel")
                            mti=400
                            if(repeat)mti=400
                            functioncode = 400
                        }else{
                            bitmap +=setbits(38)
                        }
                    }else{
                        bitmap +=setbits(37)
                    }

                    bitmap += setbits(24,39)
                    bitmap -= setbits(55)
                    bitmap -= setbits(47)


                    respcode = "17"
                }



            }
            OperationType.REPAYMENT ->{
                _log.writeLog( "Prepare Repayment Request")
                mti = 200
                processingCode = "210000"
                poscondcode = 0


                fld47.paymentsCount = transData.paymentsCount
                fld47.accountNumner = transData.accountNumber

                bitmap = setbits(2,3,4,7,11,22,25,41,47,49,64)

                if (pan == "" || pan.length > 19){
                    _log.writeLog( "PAN should be set with length less or equal 19")
                    return null
                }
                if (amount <= 0){
                    _log.writeLog( "Zero amount not allowed for purchase")
                    return null
                }
                if(stan <= 0){
                    _log.writeLog( "STAN should be greater than zero")
                    return null
                }

                if(tid == "" || tid.length != 8){
                    _log.writeLog( "TID should be set with length 8")
                    return null
                }
                if(currencycode <= 0 || currencycode > 999 ){
                    _log.writeLog( "Wrong Currency Code")
                    return null
                }
                if(expdt <= 0 || expdt > 9999){
                    _log.writeLog( "Wrong Expiration Date. Field has been skipped")
                }else{
                    bitmap += setbits(14)
                }
                if(countrycode > 0){
                    if(countrycode > 999){
                        _log.writeLog( "Wrong Country Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(19)
                    }
                }
                if(cardseqnum > 0){
                    if(cardseqnum > 999){
                        _log.writeLog( "Wrong Card Sequence Number Length. Field has been skipped")
                    }else{
                        //bitmap += setbits(23)
                    }
                }
                if(pincaptcode > 0){
                    if(pincaptcode > 99){
                        _log.writeLog( "Wrong Pin Capture Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(26)
                    }
                }
                if(acquirerid != ""){
                    if(acquirerid.length > 11){
                        _log.writeLog( "Wrong Acquirer ID Length. Field has been skipped")
                    }else{
                        bitmap += setbits(32)
                    }
                }
                if(track2 != ""){
                    if(track2.length > 37){
                        _log.writeLog( "Wrong Track2 Length. Field has been skipped")
                    }else{
                        bitmap += setbits(35)
                    }
                }
                if(mid != ""){
                    if(mid.length > 15){
                        _log.writeLog( "Wrong Terminal ID Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(42)
                    }
                }
                if(termname != ""){
                    if(termname.length > 40){
                        _log.writeLog( "Wrong Terminal Location/Name Length. Field has been skipped")
                    }else{
                        bitmap += setbits(43)
                    }
                }
                if(track1 != ""){
                    if(track1.length > 75){
                        _log.writeLog( "Wrong Track1 Length. Field has been skipped")
                    }else{
                        bitmap += setbits(45)
                    }
                }
                if(pin != ""){
                    if(pin.length != 16){
                        _log.writeLog( "Wrong Pinblock Length. Field has been skipped")
                    }else{
                        bitmap += setbits(52)
                    }
                }
                if(iccdata != ""){
                    if(iccdata.length > 1024 || iccdata.length % 2 != 0){
                        _log.writeLog( "Wrong ICC Data Length. Field has been skipped")
                    }else if(!isHexadecimal(iccdata)) {
                        _log.writeLog( "ICC Data Not Hexademical. Field has been skipped")
                    }else{
                        bitmap += setbits(55)
                    }
                }

                if(cancel){
                    mti = 400
                    if(repeat)mti = 400

                    functioncode = 400

                    if(refnum == ""){
                        if(authcode == "") {
                            _log.writeLog( "No RRN and AUTHCODE - possible auto-cancel")
                            mti=400
                            if(repeat)mti=400
                            functioncode = 400
                        }else{
                            bitmap +=setbits(38)
                        }
                    }else{
                        bitmap +=setbits(37)
                    }

                    bitmap += setbits(24,39)
                    bitmap -= setbits(55)
                    bitmap -= setbits(47)


                    respcode = "17"
                }



            }

            OperationType.REFUND ->{
                _log.writeLog( "Prepare Refund Request")
                mti = 200
                processingCode = "200000"
                poscondcode = 0
                bitmap = setbits(2,3,4,7,11,22,25,37,41,49,64)

                if (pan == "" || pan.length > 19){
                    _log.writeLog( "PAN should be set with length less or equal 19")
                    return null
                }
                if (amount <= 0){
                    _log.writeLog( "Zero amount not allowed for authorisation")
                    return null
                }
                if(stan <= 0){
                    _log.writeLog( "STAN should be greater than zero")
                    return null
                }
                if(!cancel && (refnum == "" || refnum.length != 12)){
                    _log.writeLog( "Reference Number should be set with length 12")
                    return null
                }
                if(tid == "" || tid.length != 8){
                    _log.writeLog( "TID should be set with length 8")
                    return null
                }
                if(currencycode <= 0 || currencycode > 999 ){
                    _log.writeLog( "Wrong Currency Code")
                    return null
                }
                if(expdt <= 0 || expdt > 9999){
                    _log.writeLog( "Wrong Expiration Date. Field has been skipped")
                }else{
                    bitmap += setbits(14)
                }
                if(countrycode > 0){
                    if(countrycode > 999){
                        _log.writeLog( "Wrong Country Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(19)
                    }
                }
                if(acquirerid != ""){
                    if(acquirerid.length > 11){
                        _log.writeLog( "Wrong Acquirer ID Length. Field has been skipped")
                    }else{
                        bitmap += setbits(32)
                    }
                }
                if(track2 != ""){
                    if(track2.length > 37){
                        _log.writeLog( "Wrong Track2 Length. Field has been skipped")
                    }else{
                        bitmap += setbits(35)
                    }
                }
                if(mid != ""){
                    if(mid.length > 15){
                        _log.writeLog( "Wrong Terminal ID Code Length. Field has been skipped")
                    }else{
                        bitmap += setbits(42)
                    }
                }
                if(termname != ""){
                    if(termname.length > 40){
                        _log.writeLog( "Wrong Terminal Location/Name Length. Field has been skipped")
                    }else{
                        bitmap += setbits(43)
                    }
                }
                if(track1 != ""){
                    if(track1.length > 75){
                        _log.writeLog( "Wrong Track1 Length. Field has been skipped")
                    }else{
                        bitmap += setbits(45)
                    }
                }
                if(cardseqnum > 0){
                    if(cardseqnum > 999){
                        _log.writeLog( "Wrong Card Sequence Number Length. Field has been skipped")
                    }else{
                        //bitmap += setbits(23)
                    }
                }
                if(pin != ""){
                    if(pin.length != 16){
                        _log.writeLog( "Wrong Pinblock Length. Field has been skipped")
                    }else{
                        bitmap += setbits(52)
                    }
                }
                if(iccdata != ""){
                    if(iccdata.length > 1024 || iccdata.length % 2 != 0){
                        _log.writeLog( "Wrong ICC Data Length. Field has been skipped")
                    }else if(!isHexadecimal(iccdata)) {
                        _log.writeLog( "ICC Data Not Hexademical. Field has been skipped")
                    }else{
                        bitmap += setbits(55)
                    }
                }

                if(cancel){
                    mti = 400
                    if(repeat)mti = 400

                    bitmap += setbits(24,39)
                    bitmap -= setbits(55)

                    functioncode = 400
                    respcode = "17"

                    if(refnum == ""){
                        bitmap -=setbits(37)
                        if(authcode == "") {
                            bitmap -=setbits(38)
                            _log.writeLog( "No RRN and AUTHCODE - possible auto-cancel")
                            mti=400
                            if(repeat)mti=400
                            functioncode = 400
                        }else{
                            bitmap +=setbits(38)
                        }
                    }else{
                        bitmap +=setbits(37)
                    }



                }


            }
            else -> {
                _log.writeLog( "Operation type $type not support")
                return null
            }
        }

        //MTI
        outmsg += mti.toString().padStart(4,'0').toByteArray().toHex()
        _log.writeLog( "MTI:${mti.toString()}")

        //BITMAP
        if(isbitset(bitmap,1))bitmaplen *=2
        printbits(bitmap)
        outmsg += bitmap.toByteArray().toHex().padEnd(bitmaplen, '0')
        _log.writeLog( "Bitmap is:  ${bitmap.toByteArray().toHex().padEnd(bitmaplen, '0')}")

        //FIELDS
        for (i in 2..bitmaplen*4){
            if(!isbitset(bitmap,i))continue

            when (i){
                2 ->{
                    outmsg += (pan.length).toString().padStart(2,'0').toString().toByteArray().toHex()
                    outmsg += pan.toByteArray().toHex()
                    _log.writeLog( "bit=2,len=${pan.length.toString()},value='************${pan.takeLast(4)}' ")
                }
                3 ->{
                    outmsg += processingCode.toByteArray().toHex()
                    _log.writeLog( "bit=3,len=6,value='$processingCode' ")
                }
                4 ->{
                    val exponent = config.currencies?.find { it.currencyCode == currencycode}?.transCurrencyExponent ?: 1
                    val decimalPlaces = exponent.toString().length - 1
                    val amtString : String = "%.${decimalPlaces}f".format(amount.toDouble()/exponent)
                    outmsg += amtString.length.toString().padStart(2,'0').toByteArray().toHex()
                    outmsg += amtString.toByteArray().toHex()
                    _log.writeLog( "bit=4,len=${amtString.length},value='$amtString' ")
                }
                7 ->{
                    if(transdatetime <= 0)transdatetime = SimpleDateFormat("MMddHHmmss", Locale.getDefault()).format(
                        Date()
                    ).toLong()
                    outmsg += transdatetime.toString().padStart(10,'0').toByteArray().toHex()
                    _log.writeLog( "bit=7,len=10,value='${transdatetime.toString().padStart(10,'0')}'")
                }
                11 ->{
                    outmsg += stan.toString().padStart(6,'0').toByteArray().toHex()
                    _log.writeLog( "bit=11,len=6,value='${stan.toString().padStart(6,'0')}'")
                }
                14 ->{
                    outmsg += expdt.toString().padStart(4,'0').toByteArray().toHex() + "3031"
                    _log.writeLog( "bit=14,len=6,value='${expdt.toString().padStart(4,'0') + "01"}'")
                }
                19 ->{
                    outmsg += countrycode.toString().padStart(4,'0').toByteArray().toHex()
                    _log.writeLog( "bit=19,len=3,value='${countrycode.toString().padStart(3,'0')}'")
                }
                22 ->{
                    outmsg += entrymode.toString().padStart(3,'0').toByteArray().toHex()
                    _log.writeLog( "bit=22,len=3,value='${entrymode.toString().padStart(3,'0')}'")
                }
                23 ->{
                    outmsg += cardseqnum.toString().padStart(4,'0').toByteArray().toHex()
                    _log.writeLog( "bit=23,len=3,value='${cardseqnum.toString().padStart(3,'0')}'")
                }
                24 ->{
                    outmsg += functioncode.toString().padStart(3,'0').toByteArray().toHex()
                    _log.writeLog( "bit=24,len=3,value='${functioncode.toString().padStart(3,'0')}'")
                }
                25 ->{
                    outmsg += poscondcode.toString().padStart(2,'0').toByteArray().toHex()
                    _log.writeLog( "bit=25,len=2,value='${poscondcode.toString().padStart(2,'0')}'")
                }
                26 ->{
                    outmsg += pincaptcode.toString().padStart(2,'0').toByteArray().toHex()
                    _log.writeLog( "bit=26,len=2,value='${pincaptcode.toString().padStart(2,'0')}'")
                }
                32 ->{
                    outmsg += acquirerid.length.toString().padStart(2,'0')
                    outmsg += acquirerid.padStart(((acquirerid.length+1)/2)*2,'0').toByteArray().toHex()
                    _log.writeLog( "bit=32,len=${acquirerid.length.toString()},value='$acquirerid'")
                }
                35 ->{
                    outmsg += track2.length.toString().padStart(2,'0').toByteArray().toHex()
                    outmsg += track2.toByteArray().toHex()

                    _log.writeLog( "bit=35,len=${track2.length.toString()},value='***'")
                }
                37 ->{
                    outmsg += refnum.toByteArray().toHex().padStart(24, '0')
                    _log.writeLog( "bit=37,len=12,value='$refnum'")
                }
                39 ->{
                    outmsg +=respcode.padStart(3, '0').toByteArray().toHex()
                    _log.writeLog( "bit=39,len=3,value='${respcode.padStart(3, '0')}'")
                }
                41 ->{
                    outmsg += tid.padEnd(8,' ').toByteArray().toHex()
                    _log.writeLog( "bit=41,len=8,value='${tid.padEnd(8,' ')}'")
                }
                42 ->{
                    outmsg += mid.padEnd(15,' ').toByteArray().toHex()
                    _log.writeLog( "bit=42,len=15,value='${mid.padEnd(15,' ')}'")
                }
                43 ->{
                    outmsg += termname.padEnd(40,' ').toByteArray().toHex()
                    _log.writeLog("bit=43,len=40,value='${termname.padEnd(40,' ')}'")
                }
                45 ->{
                    outmsg += track1.length.toString().padStart(2,'0')
                    outmsg += track1.toByteArray().toHex()
                    _log.writeLog( "bit=45,len=${track1.length.toString()},value='$track1'")
                }
                47 ->{
                    val f47out = build47(fld47)
                    outmsg += (f47out.length/2).toString().padStart(4,'0')
                    outmsg += f47out
                    _log.writeLog( "bit=47,len=${f47out.length.toString()},value='$f47out'")
                }
                49 ->{
                    outmsg += currencycode.toString().padStart(3,'0').toByteArray().toHex()
                    _log.writeLog( "bit=49,len=3,value='${currencycode.toString().padStart(3,'0')}'")
                }
                51 ->{
                    outmsg += currencycodeExchange.toString().padStart(3,'0').toByteArray().toHex()
                    _log.writeLog( "bit=51,len=3,value='${currencycodeExchange.toString().padStart(3,'0')}'")
                }
                52 ->{
                    outmsg += pin
                    _log.writeLog( "bit=52,len=16,value='***'")
                }
                55 ->{
                    outmsg += (iccdata.length/2).toString().padStart(4,'0')
                    outmsg += iccdata.uppercase()
                    _log.writeLog( "bit=55,len=${iccdata.length},value='${iccdata.uppercase()}'")
                }
                64 ->{
                    macdata = _crypto.calculateMac(outmsg)
                    outmsg += macdata.padStart(16,'0')
                    _log.writeLog( "bit=64,len=8,value='${macdata.padStart(16,'0')}'")
                }
                else -> {
                    _log.writeLog( "Field $i not supported")
                    return null
                }
            }

        }
        }

       // _log.writeLog( "Message: $outmsg")

        return if (type == OperationType.KEY_REQUEST || type == OperationType.TID_CHECK) {
            outmsg
        } else {
            val encodedOutMsg = _secureISO.encodeMessage(outmsg, transData.tid)
            _log.writeLog( "Encoded message: $encodedOutMsg")
            encodedOutMsg
        }

    }


    private fun printbits(bitmap : BitSet){
        var bitsstr : String = ""
        var first :  Boolean = true



        for (i in 1..128){
            if(bitmap.get(7-((i-1) % 8) +((i -1)/ 8) * 8)){
                if(first){
                    first = false
                }else{
                    bitsstr += ", "
                }
                bitsstr += i
            }
        }

        _log.writeLog( "Bitmap Bits: $bitsstr")


    }



    private fun parse47(f47 : String) : Int {
        var tag : String = ""
        var len : Int = 0
        var value : String = ""
        var i : Int = 0

        while (i < f47.length){
            tag = f47.substring(i,i+8).fromHex()
            i += 8
            len = f47.substring(i,i+4).fromHex().HexToInt()*2
            i += 4
            value = f47.substring(i,i+len)
            i += len
            _log.writeLog( "[TAG: $tag][LEN: ${(len/2).toString()}] '${value.fromHex()}'")

            when(tag){
                "FF01"->{
                    fld47.key[0] = parse_key_tag(value)
                }
                "FF02"->{
                    fld47.key[1] = parse_key_tag(value)
                }
                "FF03"->{
                    fld47.key[2] = parse_key_tag(value)
                }
                "FF04"->{
                    fld47.key[3] = parse_key_tag(value)
                }
                "FF05"->{
                    fld47.key[4] = parse_key_tag(value)
                }
                "FF06"->{
                    fld47.key[5] = parse_key_tag(value)
                }
                "FF07"->{
                    fld47.key[6] = parse_key_tag(value)
                }
                "FF08"->{
                    fld47.key[7] = parse_key_tag(value)
                }
                "FF09"->{
                    fld47.key[8] = parse_key_tag(value)
                }
                "FF0A"->{
                    fld47.key[9] = parse_key_tag(value)
                }
                "FF0B"->{
                    fld47.key[10] = parse_key_tag(value)
                }
                "FF0C"->{
                    fld47.key[11] = parse_key_tag(value)
                }
                "FF0D"->{
                    fld47.key[12] = parse_key_tag(value)
                }
                "FF0E"->{
                    fld47.key[13] = parse_key_tag(value)
                }
                "FF0F"->{
                    fld47.key[14] = parse_key_tag(value)
                }
                "FFFF"->{
                    parse_addldata_tag(value, fld47)
                }

                else ->{
                    _log.writeLog("Parsing error")
                    return -1
                }
            }

        }

        return f47.length
    }



    private fun build47(f47 : Field47) : String{
        var outmsg : String = ""

        val ff01 = make_key_tag(f47.key[0])
        val ff02 = make_key_tag(f47.key[1])
        val ff03 = make_key_tag(f47.key[2])
        val ff04 = make_key_tag(f47.key[3])
        val ff05 = make_key_tag(f47.key[4])
        val ff06 = make_key_tag(f47.key[5])
        val ff07 = make_key_tag(f47.key[6])
        val ff08 = make_key_tag(f47.key[7])
        val ff09 = make_key_tag(f47.key[8])
        val ff0a = make_key_tag(f47.key[9])
        val ff0b = make_key_tag(f47.key[10])
        val ff0c = make_key_tag(f47.key[11])
        val ff0d = make_key_tag(f47.key[12])
        val ff0e = make_key_tag(f47.key[13])
        val ff0f = make_key_tag(f47.key[14])



        if(ff01 != "")outmsg += "FF01".toByteArray().toHex()+"%02X".format((ff01.length/4)).toByteArray().toHex()+ff01
        if(ff02 != "")outmsg += "FF02".toByteArray().toHex()+"%02X".format((ff02.length/4)).toByteArray().toHex()+ff02
        if(ff03 != "")outmsg += "FF03".toByteArray().toHex()+"%02X".format((ff03.length/4)).toByteArray().toHex()+ff03
        if(ff04 != "")outmsg += "FF04".toByteArray().toHex()+"%02X".format((ff04.length/4)).toByteArray().toHex()+ff04
        if(ff05 != "")outmsg += "FF05".toByteArray().toHex()+"%02X".format((ff05.length/4)).toByteArray().toHex()+ff05
        if(ff06 != "")outmsg += "FF06".toByteArray().toHex()+"%02X".format((ff06.length/4)).toByteArray().toHex()+ff06
        if(ff07 != "")outmsg += "FF07".toByteArray().toHex()+"%02X".format((ff07.length/4)).toByteArray().toHex()+ff07
        if(ff08 != "")outmsg += "FF08".toByteArray().toHex()+"%02X".format((ff08.length/4)).toByteArray().toHex()+ff08
        if(ff09 != "")outmsg += "FF09".toByteArray().toHex()+"%02X".format((ff09.length/4)).toByteArray().toHex()+ff09
        if(ff0a != "")outmsg += "FF0A".toByteArray().toHex()+"%02X".format((ff0a.length/4)).toByteArray().toHex()+ff0a
        if(ff0b != "")outmsg += "FF0B".toByteArray().toHex()+"%02X".format((ff0b.length/4)).toByteArray().toHex()+ff0b
        if(ff0c != "")outmsg += "FF0C".toByteArray().toHex()+"%02X".format((ff0c.length/4)).toByteArray().toHex()+ff0c
        if(ff0d != "")outmsg += "FF0D".toByteArray().toHex()+"%02X".format((ff0d.length/4)).toByteArray().toHex()+ff0d
        if(ff0e != "")outmsg += "FF0E".toByteArray().toHex()+"%02X".format((ff0e.length/4)).toByteArray().toHex()+ff0e
        if(ff0f != "")outmsg += "FF0F".toByteArray().toHex()+"%02X".format((ff0f.length/4)).toByteArray().toHex()+ff0f


        if(fld47.passport != null || fld47.paymentsCount != null || fld47.accountNumner != null){
            var ffff : String = ""
            if(fld47.passport != "")ffff += "DF01".toByteArray().toHex()+"%02X".format(fld47.passport?.length?.toByte()).toByteArray().toHex()+fld47.passport?.toByteArray()?.toHex()?.toByteArray()?.toHex()
            if(fld47.paymentsCount != "")ffff += "DF02".toByteArray().toHex()+"%02X".format(fld47.paymentsCount?.length?.toByte()).toByteArray().toHex()+fld47.paymentsCount?.toByteArray()?.toHex()?.toByteArray()?.toHex()
            if(fld47.accountNumner != "")ffff += "DF03".toByteArray().toHex()+"%02X".format(fld47.accountNumner?.length?.toByte()).toByteArray().toHex()+fld47.accountNumner?.toByteArray()?.toHex()?.toByteArray()?.toHex()

            if(ffff != "")outmsg += "FFFF".toByteArray().toHex()+"%02X".format((ffff.length/4)).toByteArray().toHex()+ffff
        }


        return outmsg
    }

    private fun parse_addldata_tag( str: String , f47: Field47) {
        var tag : String = ""
        var len : Int = 0
        var value : String = ""
        var i : Int = 0

        while (i < str.length){
            tag = str.substring(i,i+8).fromHex()
            i += 8
            len = str.substring(i,i+4).fromHex().HexToInt()*2
            i += 4
            value = str.substring(i,i+len)
            i += len
            _log.writeLog( ">>>>[TAG: $tag][LEN: ${(len/2).toString()}] '${value.fromHex()}'")

            when(tag){
                "DF01"->{
                    f47.transHash = value.fromHex()
                }
                "DF02"->{
                    f47.transHashLink = value.fromHex()
                }
                else ->{
                    _log.writeLog("Parsing error")

                }
            }

        }

    }
    private fun parse_key_tag( str : String ) : KeyData {
        var tag : String = ""
        var len : Int = 0
        var value : String = ""
        var i : Int = 0

        val key = KeyData()

        while (i < str.length){
            tag = str.substring(i,i+8).fromHex()
            i += 8
            len = str.substring(i,i+4).fromHex().HexToInt()*2
            i += 4
            value = str.substring(i,i+len)
            i += len
            _log.writeLog( ">>>>[TAG: $tag][LEN: ${(len/2).toString()}] '${value.fromHex()}'")

            when(tag){
                "DF20"->{
                    key.key_id = value.fromHex()
                }
                "DF21"->{
                    key.key_status = value.fromHex()
                }
                "DF22"->{
                    key.kcv = value.fromHex()
                }
                "DF23"->{
                    key.key_alg = value.fromHex()
                }
                "DF24"->{
                    key.key_type = value.fromHex()
                }
                "DF25"->{
                    key.master_key_id = value.fromHex()
                }
                "DF26"->{
                    key.key_ident_scheme = value.fromHex()
                }
                "DF27"->{
                    key.requested_action = value.fromHex()
                }
                "DF28"->{
                    key.master_key_type = value.fromHex()
                }
                "DF29"->{
                    key.replacemenet_key_id = value.fromHex()
                }
                "DF40"->{
                    key.key_block_format_code = value.fromHex()
                }
                "DF41"->{
                    key.key_block = value.fromHex()
                }
                "DF50"->{
                    key.action_code = value.fromHex()
                }
                else ->{
                    _log.writeLog("Parsing error")
                    return key
                }
            }

        }
        return key
    }

    private fun make_key_tag( key : KeyData) : String {
        var outmsg : String = ""

        if(key.key_id != "")outmsg += "DF20".toByteArray().toHex()+"%02X".format(key.key_id.length.toByte()).toByteArray().toHex()+key.key_id.toByteArray().toHex().toByteArray().toHex()
        if(key.key_status != "")outmsg += "DF21".toByteArray().toHex()+"%02X".format(key.key_status.length.toByte()).toByteArray().toHex()+key.key_status.toByteArray().toHex().toByteArray().toHex()
        if(key.kcv != "")outmsg += "DF22".toByteArray().toHex()+"%02X".format(key.kcv.length.toByte()).toByteArray().toHex()+key.kcv.toByteArray().toHex().toByteArray().toHex()
        if(key.key_alg != "")outmsg += "DF23".toByteArray().toHex()+"%02X".format(key.key_alg.length.toByte()).toByteArray().toHex()+key.key_alg.toByteArray().toHex().toByteArray().toHex()
        if(key.key_type != "")outmsg += "DF24".toByteArray().toHex()+"%02X".format(key.key_type.length.toByte()).toByteArray().toHex()+key.key_type.toByteArray().toHex().toByteArray().toHex()
        if(key.master_key_id != "")outmsg += "DF25".toByteArray().toHex()+"%02X".format(key.master_key_id.length.toByte()).toByteArray().toHex()+key.master_key_id.toByteArray().toHex().toByteArray().toHex()
        if(key.key_ident_scheme != "")outmsg += "DF26".toByteArray().toHex()+"%02X".format(key.key_ident_scheme.length.toByte()).toByteArray().toHex()+key.key_ident_scheme.toByteArray().toHex().toByteArray().toHex()
        if(key.requested_action != "")outmsg += "DF27".toByteArray().toHex()+"%02X".format(key.requested_action.length.toByte()).toByteArray().toHex()+key.requested_action.toByteArray().toHex().toByteArray().toHex()
        if(key.master_key_type != "")outmsg += "DF28".toByteArray().toHex()+"%02X".format(key.master_key_type.length.toByte()).toByteArray().toHex()+key.master_key_type.toByteArray().toHex().toByteArray().toHex()
        if(key.replacemenet_key_id != "")outmsg += "DF29".toByteArray().toHex()+"%02X".format(key.replacemenet_key_id.length.toByte()).toByteArray().toHex()+key.replacemenet_key_id.toByteArray().toHex().toByteArray().toHex()
        if(key.key_block_format_code != "")outmsg += "DF40".toByteArray().toHex()+"%02X".format(key.key_block_format_code.length.toByte()).toByteArray().toHex()+key.key_block_format_code.toByteArray().toHex().toByteArray().toHex()
        if(key.key_block != "")outmsg += "DF41".toByteArray().toHex()+"%02X".format(key.key_block.length.toByte()).toByteArray().toHex()+key.key_block.toByteArray().toHex().toByteArray().toHex()
        if(key.action_code != "")outmsg += "DF50".toByteArray().toHex()+"%02X".format(key.action_code.length.toByte()).toByteArray().toHex()+key.action_code.toByteArray().toHex().toByteArray().toHex()

        return outmsg
    }


    internal class Field47(
        var key: Array<KeyData> = Array(15) { KeyData() },
        var transHash: String? = null,
        var transHashLink: String? = null,
        var passport : String? = null,
        var paymentsCount : String? = null,
        var accountNumner : String? = null
    )


    internal class KeyData (
        var key_id : String = "",
        var key_status : String = "",
        var kcv : String = "",
        var key_alg : String = "",
        var key_type : String = "",
        var master_key_id : String = "",
        var key_ident_scheme : String = "",
        var requested_action : String = "",
        var master_key_type : String = "",

        var replacemenet_key_id : String = "",
        var key_block_format_code : String = "",
        var key_block : String = "",
        var action_code : String = "",
    )

}