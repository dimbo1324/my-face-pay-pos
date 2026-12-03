package com.pos.core.crypto

interface ICrypto {
    fun saveMasterKey(key : String) : Int

    fun savePinKey(key: String) : Int

    fun saveMacKey(key: String) : Int

    fun saveEncKey(key: String) : Int

    fun saveKlkKey(key: String) : Int

    fun getMasterKeyKCV() : String

    fun getPinKeyKCV() : String

    fun getMacKeyKCV() : String

    fun getEncKeyKCV() : String

    fun getKlkKeyKCV() : String

    fun calculateMac(macdata : String) : String

    fun generateSessionKeyA(basisData1: String): String

    fun generateSessionKeyB(sessionKeyA: String, basisData2: String): String

    fun getEncodedMessage(messageMultipleOf8Bytes: String, sessionKey: String, basisData2: String): String

    fun getDecodedMessage(message: String, sessionKey: String, basisData2: String): String
}