package com.pos.core.crypto.newpos

import com.pos.core.crypto.ICrypto
import com.pos.core.logger.Logger
import com.pos.core.terminal.newpos.utils.ByteUtil
import com.pos.core.terminal.newpos.utils.ISOUtil
import com.pos.core.toHex
import com.pos.device.ped.KeySystem
import com.pos.device.ped.KeyType
import com.pos.device.ped.MACMode
import com.pos.device.ped.Ped
import com.pos.device.ped.Ped.TDEA_ENCRYPT
import com.pos.device.ped.Ped.TDEA_MODE_ECB
import org.bouncycastle.jce.provider.BouncyCastleProvider
import java.security.Security
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec


class NewPosCrypto(
    val _log : Logger,
) : ICrypto {

    private val MK_INDEX = 0
    private val PIN_INDEX = 1
    private val MAC_INDEX = 2
    private val ENC_INDEX = 3
    private val KLK_INDEX = 4
    private val ENC_SI_INDEX = 5
    private val SI_TMP_INDEX = 6

    override fun saveMasterKey(key: String) : Int {
        _log.writeLog("saveMasterKey [$key]")
        _log.writeAudit(null,"ADMIN","Master Key saved")
        val rc = Ped.getInstance().injectKey(
            KeySystem.MS_DES,
            KeyType.KEY_TYPE_MASTK, MK_INDEX, ISOUtil.str2bcd(key, false))
        _log.writeLog("Key Save RC: $rc")
        return rc
    }

    override fun saveMacKey(key: String) :Int{
        _log.writeLog("saveMacKey [$key]")
        val rc = Ped.getInstance().writeKey(
            KeySystem.MS_DES,
            KeyType.KEY_TYPE_MACK,KLK_INDEX,MAC_INDEX,0,
            ISOUtil.str2bcd(key, false))
        _log.writeLog("Key Save RC: $rc")
        return rc
    }

    override fun savePinKey(key: String) : Int {
        _log.writeLog("savePinKey [$key]")
        val rc = Ped.getInstance().writeKey(
            KeySystem.MS_DES,
            KeyType.KEY_TYPE_PINK,KLK_INDEX,PIN_INDEX,0,
            ISOUtil.str2bcd(key, false))
        _log.writeLog("Key Save RC: $rc")
        return rc
    }

    override fun saveEncKey(key: String) : Int {
        _log.writeLog("saveEncKey [$key]")
        var rc = Ped.getInstance().writeKey(
            KeySystem.MS_DES,
            KeyType.KEY_TYPE_EAK,KLK_INDEX,ENC_INDEX,0,
            ISOUtil.str2bcd(key, false))
        _log.writeLog("Key Save RC: $rc")

        val halfENC = key.take(16)
        val enc_si = halfENC + halfENC

        rc = Ped.getInstance().writeKey(
            KeySystem.MS_DES,
            KeyType.KEY_TYPE_EAK,KLK_INDEX,ENC_SI_INDEX,0,
            ISOUtil.str2bcd(enc_si, false))
        _log.writeLog("Key for SI Save RC: $rc")

        return rc
    }

    override fun saveKlkKey(key: String) : Int {
        _log.writeLog("saveKlkKey [$key]")
        val rc = Ped.getInstance().writeKey(
            KeySystem.MS_DES,
            KeyType.KEY_TYPE_MASTK,MK_INDEX,KLK_INDEX,0,
            ISOUtil.str2bcd(key, false))
        _log.writeLog("Key Save RC: $rc")
        return rc
    }

    override fun getMasterKeyKCV(): String {
        _log.writeLog("getMasterKeyKCV")
        val kcv = Ped.getInstance().getWorkKeyKCV(KeySystem.MS_DES, KeyType.KEY_TYPE_MASTK,MK_INDEX)
        _log.writeLog("KCV: ${kcv.toHex().take(6)}")
        return kcv.toHex().take(6)
    }
    override fun getPinKeyKCV(): String {
        _log.writeLog("getPinKeyKCV")
        val kcv = Ped.getInstance().getWorkKeyKCV(KeySystem.MS_DES, KeyType.KEY_TYPE_PINK,PIN_INDEX)
        _log.writeLog("KCV: ${kcv.toHex().take(6)}")
        return kcv.toHex().take(6)
    }
    override fun getMacKeyKCV(): String {
        _log.writeLog("getMacKeyKCV")
        val kcv = Ped.getInstance().getWorkKeyKCV(KeySystem.MS_DES, KeyType.KEY_TYPE_MACK,MAC_INDEX)
        _log.writeLog("KCV: ${kcv.toHex().take(6)}")
        return kcv.toHex().take(6)
    }
    override fun getEncKeyKCV(): String {
        _log.writeLog("getMasterKeyKCV")
        val kcv = Ped.getInstance().getWorkKeyKCV(KeySystem.MS_DES, KeyType.KEY_TYPE_EAK,ENC_INDEX)
        _log.writeLog("KCV: ${kcv.toHex().take(6)}")
        return kcv.toHex().take(6)
    }
    override fun getKlkKeyKCV(): String {
        _log.writeLog("getMasterKeyKCV")
        val kcv = Ped.getInstance().getWorkKeyKCV(KeySystem.MS_DES, KeyType.KEY_TYPE_MASTK,KLK_INDEX)
        _log.writeLog("KCV: ${kcv.toHex().take(6)}")
        return kcv.toHex().take(6)
    }

    override fun calculateMac(macdata: String): String {
        _log.writeLog("calculateMac")

        val len = macdata.length.div(2)
        var macIn = ByteArray(len + 7 shr 3 shl 3)
        System.arraycopy(ByteUtil.hexStr2Bytes(macdata), 0, macIn, 0, len)
        val mac = Ped.getInstance().getMac(KeySystem.MS_DES,MAC_INDEX,MACMode.MAC_MODE_EMV,macIn)
        return mac.toHex().take(16)
    }

    override fun generateSessionKeyA(basisData1: String): String {
        _log.writeLog("generateSessionKeyA")
        val dataInA = basisData1.toByteArray()
        val initializedVector = ByteUtil.hexStr2Bytes("0000000000000000")
        var dataOutA = ByteArray(dataInA.size)

        dataOutA = Ped.getInstance().desDencryptUnified(
            KeySystem.MS_DES,
            KeyType.KEY_TYPE_EAK,
            ENC_SI_INDEX,
            TDEA_ENCRYPT or TDEA_MODE_ECB,
            initializedVector,
            dataInA
        )

        return ByteUtil.bytes2HexStr(dataOutA)
    }

    override fun generateSessionKeyB(sessionKeyA: String, basisData2: String): String {
        _log.writeLog("generateSessionKeyB")
        val initializedVector = ByteUtil.hexStr2Bytes("0000000000000000")

        val tdkBytesB = ByteUtil.hexStr2Bytes(sessionKeyA)


        val dataInB = ByteUtil.hexStr2Bytes(basisData2)
        var dataOut = ByteArray(dataInB.size)

        val key: SecretKey = SecretKeySpec(tdkBytesB, "DES")
        val desCipher = Cipher.getInstance("DES/ECB/PKCS5Padding")
        desCipher.init(Cipher.ENCRYPT_MODE, key)
        dataOut = desCipher.doFinal(dataInB)


        return ByteUtil.bytes2HexStr(dataOut).take(16)
    }


    override fun getEncodedMessage(messageMultipleOf8Bytes: String, sessionKey: String, basisData2: String): String {
        _log.writeLog("getEncodedMessage")
        val initializedVector = ByteUtil.hexStr2Bytes(basisData2)


        val dataInB = ByteUtil.hexStr2Bytes(messageMultipleOf8Bytes)
        var dataOut = ByteArray(dataInB.size)

        Security.addProvider(BouncyCastleProvider())
        val key: SecretKey = SecretKeySpec(ByteUtil.hexStr2Bytes(sessionKey), "DESede")
        val ivSpec = IvParameterSpec(initializedVector)
        val desCipher = Cipher.getInstance("DESede/CBC/NoPadding")
        desCipher.init(Cipher.ENCRYPT_MODE, key, ivSpec)
        dataOut = desCipher.doFinal(dataInB)


        return ByteUtil.bytes2HexStr(dataOut)
    }

    override fun getDecodedMessage(message: String, sessionKey: String, basisData2: String): String {
        _log.writeLog("getDecodedMessage")
        val initializedVector = ByteUtil.hexStr2Bytes(basisData2)

        val dataInB = ByteUtil.hexStr2Bytes(message)
        var dataOut = ByteArray(dataInB.size)

        Security.addProvider(BouncyCastleProvider())
        val key: SecretKey = SecretKeySpec(ByteUtil.hexStr2Bytes(sessionKey), "DESede")
        val ivSpec = IvParameterSpec(initializedVector)
        val desCipher = Cipher.getInstance("DESede/CBC/NoPadding")
        desCipher.init(Cipher.DECRYPT_MODE, key, ivSpec)
        dataOut = desCipher.doFinal(dataInB)


        return ByteUtil.bytes2HexStr(dataOut)
    }
}