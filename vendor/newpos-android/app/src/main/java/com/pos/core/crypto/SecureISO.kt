package com.pos.core.crypto

import com.pos.core.logger.Logger
import com.pos.core.terminal.newpos.utils.ByteUtil
import java.time.LocalDateTime
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import javax.inject.Inject
import kotlin.experimental.xor
import kotlin.random.Random

class SecureISO @Inject constructor(
    private val _crypto: ICrypto,
    private val _log: Logger
) {


    var decoded : Boolean = false
    var sndheader : String = ""

    fun encodeMessage(message: String, tid: String): String {
        _log.writeLog("SecureISO: start encode message")//: $message")


        val basisData0 = generateBasisData0()
        _log.writeLog("basisData0 = $basisData0")

        val basisData2 = generateBasisData2()
        _log.writeLog("basisData2 = $basisData2")

        val basisData1 = getBasisData1(basisData0, basisData2)
        _log.writeLog("basisData1 = $basisData1")

        val sessionKeyA = _crypto.generateSessionKeyA(basisData1)
        _log.writeLog("sessionKeyA = $sessionKeyA")

        val sessionKeyB = _crypto.generateSessionKeyB(sessionKeyA, basisData2)
        _log.writeLog("sessionKeyB = $sessionKeyB")

        val messageMultipleOf8Bytes = getMessageMultipleOf8Bytes(message)
        //_log.writeLog("messageMultipleOf8Bytes = $messageMultipleOf8Bytes")

        val sessionKey = sessionKeyA + sessionKeyB
        val encodedMessage =  _crypto.getEncodedMessage(
                messageMultipleOf8Bytes,
                sessionKey,
                basisData2
            )
        _log.writeLog("encodedMessage = $encodedMessage")

        val header =
            "0A0C0000$basisData0$basisData2${ByteUtil.bytes2HexStr(tid.toByteArray())}01023031"
        sndheader = header
        _log.writeLog("header = $header")

        val encodedMessageWithHeader = header + encodedMessage
        _log.writeLog("encodedMessageWithHeader = $encodedMessageWithHeader")

        _log.writeLog("SecureISO: end encode message")

        return encodedMessageWithHeader


    }


    fun decodeMessage(message: String): String {
        _log.writeLog("SecureISO: start decode message: $message")

        val decodedMessage = if (isMessageEncodedBySecureISO(message)) {
            decoded = true

            val header = message.take(56)
            val body = message.drop(56)

            val basisData0: String = getBasisData0FromHeader(header)
            _log.writeLog("basisData0 = $basisData0")

            val basisData2: String = getBasisData2FromHeader(header)
            _log.writeLog("basisData2 = $basisData2")

            val basisData1 = getBasisData1(basisData0, basisData2)
            _log.writeLog("basisData1 = $basisData1")

            val sessionKeyA = _crypto.generateSessionKeyA(basisData1)
            _log.writeLog("sessionKeyA = $sessionKeyA")

            val sessionKeyB = _crypto.generateSessionKeyB(sessionKeyA, basisData2)
            _log.writeLog("sessionKeyB = $sessionKeyB")

            val sessionKey = sessionKeyA + sessionKeyB
            _log.writeLog("sessionKey = $sessionKey")

            val decodedMessageWithMultipleOf8Bytes = _crypto.getDecodedMessage(
                    message = body,
                    sessionKey = sessionKey,
                    basisData2 = basisData2
                )
            decodedMessageWithMultipleOf8Bytes.dropLast(
                decodedMessageWithMultipleOf8Bytes.length - decodedMessageWithMultipleOf8Bytes.lastIndexOf(
                    "80"
                )
            )
        } else {
            message
        }

        //_log.writeLog("decoded message = $decodedMessage")
        _log.writeLog("SecureISO: end decode message")

        return decodedMessage

    }


    private fun generateBasisData0(): String {
        val randomBytes = Random.Default.nextBytes(4)
        return ByteUtil.bytes2HexStr(randomBytes)
    }

    private fun generateBasisData2(): String {
        val nowDateTime = LocalDateTime.now(ZoneOffset.UTC)
        return nowDateTime.format(DateTimeFormatter.ofPattern("yyyyMMddHHmmssSS"))
    }

    private fun getBasisData1(basisData0: String, basisData2: String): String {
        _log.writeLog("Generating basisData1")
        val basisData0ByteArray = ByteUtil.hexStr2Bytes(basisData0)
        val basisData2ByteArray = ByteUtil.hexStr2Bytes(basisData2)

        val firstXor = basisData0ByteArray.mapIndexed { index, byte -> byte.xor(basisData2ByteArray[index]) }.toByteArray()
        _log.writeLog("| firstXor = ${ByteUtil.bytes2HexStr(firstXor)}")

        val last4BytesOfBasisData2 = basisData2ByteArray.drop(4).toMutableList().mapIndexed { index, byte ->
            if (index == 2 || index == 3) 0 else byte
        }.toByteArray()
        val secondXor = firstXor.mapIndexed { index, byte -> byte.xor(last4BytesOfBasisData2[index]) }.toByteArray()

        val basisData1 = ByteUtil.bytes2HexStr(secondXor)
        _log.writeLog("| secondXor = $basisData1")
        _log.writeLog("End generating basisData1")

        return basisData1
    }

    private fun getMessageMultipleOf8Bytes(messageForDecode: String): String {
        var messageForDecodeByteArray = ByteUtil.hexStr2Bytes(messageForDecode)
        messageForDecodeByteArray += byteArrayOf(0x80.toByte())
        while (messageForDecodeByteArray.size % 8 != 0) {
            messageForDecodeByteArray += byteArrayOf(0x00.toByte())
        }
        return ByteUtil.bytes2HexStr(messageForDecodeByteArray)
    }

    private fun isMessageEncodedBySecureISO(message: String): Boolean {
        return message.take(8) == "0A0C0000"
    }

    private fun getBasisData0FromHeader(header: String): String {
        return header.substring(8, 16)
    }

    private fun getBasisData2FromHeader(header: String): String {
        return header.substring(16, 32)
    }

}
