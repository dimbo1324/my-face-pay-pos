package com.pos.core.TMS

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.location.Criteria
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.location.OnNmeaMessageListener
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.util.Base64
import androidx.core.app.ActivityCompat
import androidx.core.content.edit
import com.google.gson.GsonBuilder
import com.google.gson.JsonSyntaxException
import com.pos.common
import com.pos.core.config.Config
import com.pos.core.config.ConfigUtils
import com.pos.core.logger.Logger
import com.pos.core.terminal.ITerminal
import com.pos.log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.sse.EventSource
import okhttp3.sse.EventSourceListener
import okhttp3.sse.EventSources
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import okhttp3.tls.decodeCertificatePem
import org.bouncycastle.asn1.x500.X500Name
import org.bouncycastle.asn1.x500.X500NameBuilder
import org.bouncycastle.asn1.x500.style.BCStyle
import org.bouncycastle.asn1.x509.AlgorithmIdentifier
import org.bouncycastle.asn1.x509.BasicConstraints
import org.bouncycastle.asn1.x509.Extension
import org.bouncycastle.cert.jcajce.JcaX509CertificateConverter
import org.bouncycastle.cert.jcajce.JcaX509CertificateHolder
import org.bouncycastle.jce.provider.BouncyCastleProvider
import org.bouncycastle.cert.jcajce.JcaX509v3CertificateBuilder
import org.bouncycastle.operator.ContentSigner
import org.bouncycastle.operator.DefaultDigestAlgorithmIdentifierFinder
import org.bouncycastle.operator.DefaultSignatureAlgorithmIdentifierFinder
import org.bouncycastle.operator.jcajce.JcaContentSignerBuilder
import org.bouncycastle.pkcs.PKCS10CertificationRequest
import org.bouncycastle.pkcs.PKCS10CertificationRequestBuilder
import java.io.IOException
import java.math.BigInteger
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.PrivateKey
import java.security.Provider
import java.security.SecureRandom
import java.security.Security
import java.security.cert.X509Certificate
import java.util.Date
import java.util.concurrent.TimeUnit
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.math.min


import android.util.Log
import androidx.annotation.RequiresApi
import androidx.compose.ui.text.toUpperCase
import com.pos.core.network.NetworkUtils
import com.pos.newUI.AppState
import com.pos.newUI.Screen
import java.util.concurrent.Executors

import kotlinx.coroutines.withContext
import java.io.File
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean

@Singleton
class TMS @Inject constructor(
    private val _context: Context,
    private val _log: Logger,
    private val _confUtils: ConfigUtils,
    private val _terminal : ITerminal
) {

    private var reconnectAttempts = 0
    private val maxReconnectAttempts = 10
    private var lastSseEventTime = System.currentTimeMillis()

    var currentUser : String = ""

    private var sseEventSource: EventSource? = null

    var clientTLS : OkHttpClient? = null

    var currentHost : String? = null
    var currentPort : Int? = null

    var isConnected : Boolean = false

    private val _prefs by lazy { _context.getSharedPreferences("DRIVER_DATA", Context.MODE_PRIVATE) }

    private var certSaved: String?
        get() = _prefs.getString("KEY_CERT_SAVED", null)
        set(value) = _prefs.edit {
            putString("KEY_CERT_SAVED", value)
        }

    var _cert = """
-----BEGIN CERTIFICATE-----
MIIB+TCCAX+gAwIBAgIUZfLb+WA5+Ujqug9UC/RcuIlW29gwCgYIKoZIzj0EAwQw
FTETMBEGA1UEAwwKb3BlbnZwbi1jYTAeFw0yNDExMTYxNDA0MzhaFw0zNDExMTQx
NDA0MzhaMBUxEzARBgNVBAMMCm9wZW52cG4tY2EwdjAQBgcqhkjOPQIBBgUrgQQA
IgNiAAR+SeIflldRzuTxO+92pXEXRm8fj48eMUCE/Xa7flNKqEqz1h8egiPz6QcV
y7EzhnM9k5SkyTrRnCG+9YHRTerGTlEA8obPRSPj+AbfcWTxijlB0khJ0fRxrkNS
GchaS7ajgY8wgYwwDAYDVR0TBAUwAwEB/zAdBgNVHQ4EFgQUmGfdylfX3LGEabqv
mLqrlw0Gg3YwUAYDVR0jBEkwR4AUmGfdylfX3LGEabqvmLqrlw0Gg3ahGaQXMBUx
EzARBgNVBAMMCm9wZW52cG4tY2GCFGXy2/lgOflI6roPVAv0XLiJVtvYMAsGA1Ud
DwQEAwIBBjAKBggqhkjOPQQDBANoADBlAjEAr9md3XkaYdbH46CSEzlTTnCOlI8Z
wdqy/I/LxL5h02xyzk/28fVTqZGQI2t8tmDqAjBYnE+JO7z5Aw5yCoT0MsjC1CM+
JQ1xEukg+2rx3pY/agvE3sBPf3j1jvjDcozbJyY=
-----END CERTIFICATE-----      
    """.trimIndent()



    init {
        runBlocking {
            _log.writeLog("Init TMS")
            val config = _confUtils.readConfig()
            if (initializeConnection(config.general?.TMSHost ?: "", config.general?.TMSPort ?: 0)) {
                startSSE()
            }
        }

    }

    private fun getSavedCert() : String? {
        return certSaved
    }

    private fun setCert(cert : String){
        certSaved = cert
    }


    private fun startSSE() {
        _log.writeLog("startSSE")
        try {
            if (clientTLS == null) {
                _log.writeLog("Unable to start SSE Connection")
                return
            }

            val sseUrl = "https://$currentHost:$currentPort/sse"
            val request = Request.Builder().url(sseUrl).build()

            val sseClient = clientTLS!!.newBuilder()
                .readTimeout(0, TimeUnit.MILLISECONDS)
                .build()

            val eventSourceFactory = EventSources.createFactory(sseClient)
            sseEventSource = eventSourceFactory.newEventSource(request, object : EventSourceListener() {
                override fun onOpen(eventSource: EventSource, response: Response) {
                    _log.writeLog("SSE connected")
                    isConnected = true
                    reconnectAttempts = 0
                    lastSseEventTime = System.currentTimeMillis()
                    startWatchdog()
                }

                override fun onEvent(eventSource: EventSource, id: String?, type: String?, data: String) {
                    if(type == "ping"){
                        lastSseEventTime = System.currentTimeMillis()
                        return
                    }
                    _log.writeLog("SSE Event: type=$type, data=$data")
                    lastSseEventTime = System.currentTimeMillis()
                    when (type) {
                        "log_request" -> CoroutineScope(Dispatchers.Main).launch {
                            try {
                                val logRequest = GsonBuilder().create().fromJson(data, LogRequestPayload::class.java)
                                sendLogs(from = logRequest.from, to = logRequest.to)
                            } catch (e: Exception) {
                                _log.writeLog("Log request parse error: ${e.localizedMessage}")
                                sendLogs()
                            }
                        }
                        "config_update" -> CoroutineScope(Dispatchers.Main).launch {
                            if(receiveConfig()){
                                common?.showInfoScreen("Config has been updated remotely. Please login again", true)
                                AppState.logout()
                            }
                        }
                        "update_cert" -> CoroutineScope(Dispatchers.Main).launch { renewCert() }
                        "send_info" -> CoroutineScope(Dispatchers.Main).launch { sendTerminalInfo() }
                    }
                }

                override fun onFailure(eventSource: EventSource, t: Throwable?, response: Response?) {
                    _log.writeLog("SSE error: ${t?.localizedMessage}")
                    isConnected = false
                    eventSource.cancel()
                    reconnectSSE()
                }

                override fun onClosed(eventSource: EventSource) {
                    _log.writeLog("SSE disconnected")
                    isConnected = false
                    reconnectSSE()
                }
            })
        }catch (e : Exception){
            e.printStackTrace()
            _log.writeLog("SSE Error(exception): ${e.localizedMessage}")
        }

    }


    private fun startWatchdog() {
        CoroutineScope(Dispatchers.IO).launch {
            while (isConnected) {
                delay(10_000)
                val idleTime = System.currentTimeMillis() - lastSseEventTime
                if (idleTime > 60_000) {
                    _log.writeLog("SSE Watchdog: no events/ping for ${idleTime / 1000} sec, reconnecting...")
                    sseEventSource?.cancel()
                    isConnected = false
                    break
                }
            }
        }
    }

    private fun reconnectSSE() {
//        if (reconnectAttempts >= maxReconnectAttempts) {
//            _log.writeLog("SSE: Maximum reconnects reached ($maxReconnectAttempts)")
//            return
//        }

        val delayMillis = min(2000L * (1 shl reconnectAttempts), 60000L)
        _log.writeLog("SSE: Reconnect after ${delayMillis / 1000} sec (Attempt ${reconnectAttempts + 1})")

        CoroutineScope(Dispatchers.IO).launch {
            delay(delayMillis)
            reconnectAttempts++
            startSSE()
        }
    }

    suspend fun sendTerminalInfo() {
        _log.writeLog("sendTerminalInfo")
        withContext(Dispatchers.IO) {
            try {
                val networkUtils = NetworkUtils(_context)
                val externalIp = networkUtils.getExternalIp()
                _log.writeLog("External IP: ${externalIp ?: "Not available"}")

                val wifiList = networkUtils.getWifiNetworks().map { WifiNetwork(it.first, it.second, it.third) }

                if (wifiList.isEmpty()) {
                    _log.writeLog("Wi-Fi networks not found")
                } else {
                    wifiList.forEach { network ->
                        _log.writeLog("Wi-Fi SSID: ${network.ssid} MAC: ${network.macAddress}, Signal: ${network.signalStrength} dBm")
                    }
                }

                val batteryManager = _context.getSystemService(Context.BATTERY_SERVICE) as BatteryManager
                val batteryLevel = batteryManager.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)

                _log.writeLog("Battery Level: $batteryLevel%")


                val gson = GsonBuilder().disableHtmlEscaping().create()


                val jsonRequest = gson.toJson(
                    requestTerminalInfo(
                        externalIP = externalIp ?: "0.0.0.0",
                        wifiAccessPoints = wifiList,
                        batteryLevel = batteryLevel
                    )
                )

                val JSON = "application/json; charset=utf-8".toMediaType()
                val body = jsonRequest.toRequestBody(JSON)
                val request = Request.Builder()
                    .url("https://$currentHost:$currentPort/terminals/system-info")
                    .post(body)
                    .build()

                _log.writeLog("Sending data to server...")

                val response: Response
                try {
                    response = clientTLS!!.newCall(request).execute()
                } catch (e: IOException) {
                    _log.writeLog("error: ${e.localizedMessage}")
                    throw e
                }

                val resp = response.body?.string()

                _log.writeLog("RESP: $resp")


            } catch (e: Exception) {
                _log.writeLog("Info Sending error: ${e.localizedMessage}")
            }
        }

    }

    fun login(login: String, password: String): Boolean {
        _log.writeLog("login")

        val user = _confUtils.readConfig().users?.find { it.login == login }
        if (user != null) {
            if (user.password?.uppercase() == password.uppercase()) {
                _log.writeLog("Success offline login [${user.login}]")
                _log.writeAudit(user.login!!, "USER", "Success Login")
                currentUser = user.login!!
                return true
            } else {
                _log.writeAudit(user.login!!, "USER", "Bad Login")
            }
        } else {
            val configLoaded = runBlocking {  return@runBlocking receiveConfig() }
            if (!configLoaded) {
                showCfgReceiveError()
            } else {
                val updatedUser = _confUtils.readConfig().users?.find { it.login == login }
                if (updatedUser != null && updatedUser.password?.uppercase() == password.uppercase()) {
                    _log.writeLog("Success online login [${updatedUser.login}]")
                    _log.writeAudit(updatedUser.login!!, "USER", "Success Login")
                    currentUser = updatedUser.login!!
                    return true
                } else if (updatedUser != null) {
                    _log.writeAudit(updatedUser.login!!, "USER", "Bad Login")
                }
            }
        }

        return false
    }

    private fun showCfgReceiveError(){
        _log.writeLog("showCfgReceiveError")
        common?.showInfoScreen("Config for this terminal not received. Please contact StreamPay team for register this device.",true)
    }

    fun checkAdminPassword(password: String) : Boolean{
        _log.writeLog("checkAdminPassword")
        val user = _confUtils.readConfig().users?.find { it.login == currentUser }
        if (user != null){
            if(user.adminpassword?.uppercase() == password.uppercase()){
                _log.writeAudit(user.login!!,"ADMIN","Admin password entered success")
                return true
            }else{
                _log.writeAudit(user.login!!,"ADMIN","Bad Admin Password")
            }
        }
        return false
    }

    fun checkOperPassword(password: String) : Boolean{
        _log.writeLog("checkOperPassword")
        val user = _confUtils.readConfig().users?.find { it.login == currentUser }
        if (user != null){
            if(user.operpassword?.uppercase() == password.uppercase()){
                _log.writeAudit(user.login!!,"MANAGER","Manager password entered success")
                return true
            }else{
                _log.writeAudit(user.login!!,"MANAGER","Bad Manager Password")
            }
        }
        return false
    }




    suspend fun sendLogs(from: String? = null, to: String? = null){
        _log.writeLog("sendLogs")
        withContext(Dispatchers.IO) {
            try {
                val gson = GsonBuilder().disableHtmlEscaping().create()
                val sn = _terminal.getSerial()
                val logs = if (from != null && to != null) {
                    log.getCommonLogsBetween(from, to)
                } else {
                    log.getCommonLogs()
                }

                val logElements = logs.map { commonLog ->
                    LogElement(
                        timestamp = commonLog.timestamp,
                        text = commonLog.text
                    )
                }

                val jsonRequest = gson.toJson(
                    requestLogSend(
                        terminalSerialNumber = sn,
                        logs = logElements
                    )
                )

                val JSON = "application/json; charset=utf-8".toMediaType()
                val body = jsonRequest.toRequestBody(JSON)
                val request = Request.Builder()
                    .url("https://$currentHost:$currentPort/terminals/logs")
                    .post(body)
                    .build()

                _log.writeLog("Sending logs...")

                val response: Response
                try {
                    response = clientTLS!!.newCall(request).execute()
                } catch (e: IOException) {
                    _log.writeLog("error: ${e.localizedMessage}")
                    throw e
                }

                val resp = response.body?.string()
                _log.writeLog("RESP: $resp")

            } catch (e: Exception) {
                _log.writeLog("Log Sending error: ${e.localizedMessage}")
            }
        }
    }

    suspend fun renewCert() : Boolean {
        _log.writeLog("renewCert")
        return  try{
            certSaved = null
            if(initializeConnection(currentHost!!,currentPort!!)){
                startSSE()
                true
            }else {
                false
            }
        }catch (e: Exception){
            _log.writeLog("Renew cert error: ${e.localizedMessage}")
            false
        }
    }

    suspend fun receiveLogo(): Boolean {
        _log.writeLog("receiveLogo")
        return withContext(Dispatchers.IO) {
            try {
                val request = Request.Builder()
                    .url("https://$currentHost:$currentPort/terminals/logo")
                    .build()

                val response: Response = try {
                    clientTLS!!.newCall(request).execute()
                } catch (e: IOException) {
                    _log.writeLog("Network error: ${e.localizedMessage}")
                    return@withContext false
                }

                val logoBytes = response.body?.bytes()
                if (logoBytes == null || logoBytes.isEmpty()) {
                    _log.writeLog("Logo is empty")
                    return@withContext false
                }

                val file = File(_context.filesDir, "logo.png")
                file.writeBytes(logoBytes)
                _log.writeLog("Logo saved to ${file.absolutePath}")


                val bitmap = BitmapFactory.decodeFile(file.absolutePath)
                if (bitmap == null) {
                    _log.writeLog("Saved file is not a valid image")
                    file.delete()
                    return@withContext false
                }

                true
            } catch (e: Exception) {
                _log.writeLog("Receive logo error: ${e.localizedMessage}")
                false
            }
        }
    }


    suspend fun receiveConfig() : Boolean{
        _log.writeLog("receiveConfig")
        return withContext(Dispatchers.IO){
            try {


                val request = Request.Builder()
                    .url("https://$currentHost:$currentPort/terminals/config?terminal_sn=${_terminal.getSerial()}")
                    .build()


                val response: Response
                try {
                    response = clientTLS!!.newCall(request).execute()
                } catch (e: IOException) {
                    _log.writeLog("error: ${e.localizedMessage}")
                    throw e
                }

                val resp = response.body?.string()

                val receivedConfig : Config = try {
                    val gson = GsonBuilder().disableHtmlEscaping().create()
                    gson.fromJson(resp, Config::class.java)
                } catch (e: JsonSyntaxException) {
                    _log.writeLog("Received config parsing error: ${e.localizedMessage}")
                    throw e
                }

                receivedConfig.general?.apply {
                    TMSHost = TMSHost.takeIf { !it.isNullOrBlank() } ?: run {
                        _log.writeLog("Warning!!! received TMSHost is null, set it by currentHost now: $currentHost")
                        currentHost
                    }.also { currentHost = it }

                    TMSPort = TMSPort.takeIf { it != null && it != 0 } ?: run {
                        _log.writeLog("Warning!!! received TMSPort is null, set it by currentPort now: $currentPort")
                        currentPort
                    }.also { currentPort = it }
                }

                try {
                    receiveLogo()
                } catch (e: Exception) {
                    _log.writeLog("Failed to receive logo: ${e.localizedMessage}")
                }

                _confUtils.saveConfig(receivedConfig)

                if(!isConnected){
                    reconnectAttempts = 0
                    startSSE()
                }

                true
            }catch (e : Exception){
                _log.writeLog("Receive config error: ${e.localizedMessage}")
                false
            }
        }
    }


    private suspend fun initializeConnection(host: String, port: Int): Boolean {
        _log.writeLog("initializeConnection")

        return withContext(Dispatchers.IO) {
            try {
                currentHost = host
                currentPort = port

                val savedCert = getSavedCert()
                if(savedCert != null){
                    clientTLS = getSSLclient(savedCert)
                    _log.writeLog("TLS Initialized successfully")
                    true
                }else{

                    val JSON = "application/json; charset=utf-8".toMediaType()
                    val gson = GsonBuilder().disableHtmlEscaping().create()
                    val sn = _terminal.getSerial()

                    _log.writeLog("Generating keypair")
                    val kpg = KeyPairGenerator.getInstance("RSA")
                    kpg.initialize(2048)
                    val kp = kpg.genKeyPair()

                    val client = getSSLclient("")
                    val csr = generateCSR(kp)

                    val jsonCSRRequest = gson.toJson(
                        requestCSR(
                            terminalSerialNumber = sn,
                            csrPem = csr
                        )
                    )

                    _log.writeLog("Sending JSON:$jsonCSRRequest")

                    val body = jsonCSRRequest.toRequestBody(JSON)
                    val request = Request.Builder()
                        .url("https://$host:$port/pki/issue-client-certificate")
                        .post(body)
                        .build()


                    val response: Response
                    try {
                        response = client.newCall(request).execute()
                    } catch (e: IOException) {
                        _log.writeLog("error: ${e.localizedMessage}")
                        throw e
                    }

                    val resp = response.body?.string()

                    val answer: requestCSRanswer = try {
                        gson.fromJson(resp, requestCSRanswer::class.java)
                    } catch (e: JsonSyntaxException) {
                        _log.writeLog("error resp: ${e.localizedMessage}")
                        throw e
                    }

                    setCert(certToPem(answer.certificatePem) + privateKeyToPem(kp.private))

                    clientTLS = getSSLclient(certToPem(answer.certificatePem) + privateKeyToPem(kp.private))
                    _log.writeLog("TLS Initialized successfully")
                    true
                }
            } catch (e: Exception) {
                _log.writeLog("TLS not initialized : ${e.localizedMessage}")
                false
            }
        }
    }

    private fun generateCSR(kp:KeyPair): String {
        _log.writeLog("generateCSR")
        val BC: Provider = BouncyCastleProvider()
        Security.addProvider(BC)

        val builder = X500NameBuilder(BCStyle.INSTANCE)


        builder.addRDN(BCStyle.CN, "SessionCert");
        builder.addRDN(BCStyle.OU, "SP");
        builder.addRDN(BCStyle.O, "StreamPay");
        builder.addRDN(BCStyle.L, "Montevideo");
        builder.addRDN(BCStyle.ST, "Uruguay");
        builder.addRDN(BCStyle.C, "UY");
        val notBefore = Date(System.currentTimeMillis() - 1000L * 60 * 60 * 24); //Yesterday
        val notAfter =  Date(System.currentTimeMillis() +  1000L * 365L * 24L * 60L * 60L); //in a year
        val sertserial = BigInteger.valueOf(SecureRandom().nextLong());

        val certGen = JcaX509v3CertificateBuilder(builder.build(),
            sertserial, notBefore, notAfter, builder.build(), kp.public)


        certGen.addExtension(Extension.basicConstraints, true, BasicConstraints(true))

        val sigGen : ContentSigner = JcaContentSignerBuilder("SHA256WithRSA").setProvider(BC).build(kp.getPrivate())
        val cert : X509Certificate = JcaX509CertificateConverter().setProvider(BC).getCertificate(certGen.build(sigGen));



        val x500name: X500Name = JcaX509CertificateHolder(cert).getSubject()
        val requestBuilder: PKCS10CertificationRequestBuilder =
            org.bouncycastle.pkcs.jcajce.JcaPKCS10CertificationRequestBuilder(
                x500name,
                cert.publicKey
            )
        val sigAlgFinder = DefaultSignatureAlgorithmIdentifierFinder()
        val digAlgFinder = DefaultDigestAlgorithmIdentifierFinder()
        val sigAlgId: AlgorithmIdentifier = sigAlgFinder.find("SHA256WithRSA")
        digAlgFinder.find(sigAlgId)
        val contentSignerBuilder = JcaContentSignerBuilder("SHA256WithRSA")

        val signer = contentSignerBuilder.build(kp.private)
        val req: PKCS10CertificationRequest = requestBuilder.build(signer)




        return encodedToPem(req.encoded)

    }

    private fun getSSLclient(certAndPrivKey: String): OkHttpClient {
        _log.writeLog("getSSLclient")

        val certificatesBuilder = HandshakeCertificates.Builder()
            .addTrustedCertificate(_cert.decodeCertificatePem())

        if (certAndPrivKey.isNotEmpty()) {
            _log.writeLog("TLS")
            val heldCertificate = HeldCertificate.decode(certAndPrivKey)
            certificatesBuilder.heldCertificate(heldCertificate)
        } else {
            _log.writeLog("No TLS")
        }

        val certificates = certificatesBuilder.build()

        return OkHttpClient.Builder()
            //.protocols(listOf(Protocol.HTTP_1_1))
            .sslSocketFactory(certificates.sslSocketFactory(), certificates.trustManager)
            .connectTimeout(10, TimeUnit.SECONDS)
            .writeTimeout(10, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .build()
    }

    private fun encodedToPem(privateKey: ByteArray): String {
        val base64PubKey = Base64.encodeToString(privateKey, Base64.DEFAULT)
        return base64PubKey.replace("(.{64})".toRegex(), "$1").replace("\n","")
    }

    private fun certToPem(base64cert: String?): String {


        return "-----BEGIN CERTIFICATE-----\n" +
                base64cert?.replace("(.{64})".toRegex(), "$1\n") +
                "\n-----END CERTIFICATE-----\n"
    }


    private fun privateKeyToPem(privateKey: PrivateKey): String {
        val base64PrvKey = Base64.encodeToString(privateKey.encoded,Base64.DEFAULT)

        return "-----BEGIN PRIVATE KEY-----\n" +
                base64PrvKey.replace("(.{64})".toRegex(), "$1\n") +
                "\n-----END PRIVATE KEY-----\n"
    }




    data class requestCSR(
        val csrPem : String,
        val terminalSerialNumber : String
    )
    data class requestCSRanswer(
        val certificatePem : String
    )


    data class requestLogSend(
        val terminalSerialNumber : String,
        val logs : List<LogElement>
    )
    data class LogElement(
        val timestamp : String,
        val text : String
    )


    data class requestTerminalInfo(
        val geoCoordinate : Coordinate? = null,
        val batteryLevel : Int,
        val externalIP : String,
        val wifiAccessPoints : List<WifiNetwork>? = null
    )

    data class Coordinate(
        val latitude : Int,
        val longitude : Int
    )

    data class WifiNetwork(
        val macAddress : String,
        val ssid : String,
        val signalStrength : Int
    )

    data class LogRequestPayload(
        val from: String,
        val to: String
    )
}