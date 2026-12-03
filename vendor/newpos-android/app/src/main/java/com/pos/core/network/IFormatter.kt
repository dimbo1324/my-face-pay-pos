package com.pos.core.network

import com.pos.core.payment.OperationType

interface IFormatter {

    fun formatIncoming(transData: TransactionData, message : String) : Int

    fun formatOutgoing(type: OperationType, transData: TransactionData): String?


}



data class TransactionData (
    var cardtype : Int = 0,
    var pintrans : Boolean = false,
    var isfallback : Boolean = false,
    var cancel : Boolean = false,
    var repeat : Boolean = false,
    var transtype : Int = 0,
    var mti : Int = 0,
    var processingCode : String = "",
    var stan : Int = 0,
    var tid : String = "",
    var pan : String = "",
    var amount : Long = 0,
    var amountExchange : Long = 0,
    var expdt : Int = 0,
    var countrycode : Int = 0,
    var entrymode : Int = 0,
    var cardseqnum : Int = 0,
    var poscondcode : Int = 0,
    var pincaptcode : Int = 0,
    var transdatetime : Long = 0,
    var localtranstime : Int = 0,
    var localtransdate : Int = 0,
    var amounttransfee : Long = 0,
    var acquirerid : String = "",
    var track2 : String = "",
    var refnum : String = "",
    var authcode : String = "",
    var respcode : String = "",
    var mid : String = "",
    var termname : String = "",
    var track1 : String = "",
    var currencycode : Int = 0,
    var currencycodeExchange : Int = 0,
    var ratio : String = "",
    var pin : String = "",
    var iccdata : String = "",
    var functioncode : Int = 0,
    var macdata : String = "",
    var checkmacdata : String = "",
    var transHash : String = "",
    var transHashLink : String = "",
    var passport : String = "",
    var paymentsCount : String = "",
    var accountNumber : String = "",
    var isSuccess : Boolean = false,

    var KLK_KCV : String = "",
    var KLK_KEY : String = "",
    var PIN_KEY : String = "",
    var MAC_KEY : String = "",
    var ENC_KEY : String = ""
    )