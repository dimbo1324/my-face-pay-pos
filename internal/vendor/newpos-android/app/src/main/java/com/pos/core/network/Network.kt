package com.pos.core.network

import com.pos.core.config.ConfigUtils
import com.pos.core.config.CERT_NTWK_CA
import com.pos.core.logger.Logger
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.net.Socket
import java.net.SocketTimeoutException
import java.security.KeyStore
import java.security.SecureRandom
import java.security.cert.CertificateFactory
import javax.inject.Inject
import javax.inject.Singleton
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.TrustManagerFactory

@Singleton
class Network @Inject constructor(
        private val _log : Logger,
        private val _configUtils : ConfigUtils
) {



    suspend fun sendRequest(
        requestBytes: ByteArray,
        requestHasBeenSent: () -> Unit = {}
    ): ByteArray = withContext(Dispatchers.IO) {
        val config = _configUtils.readConfig()
        val host = config.general?.transHostIp ?: ""
        val port = config.general?.transHostPort ?: 0
        val useSSL = config.general?.useSSL == 1
        val timeout = 25
        val readIdleTimeout = 500

        _log.writeLog("Request sending... [$host:$port] ${if (useSSL) "[SSL]" else "[PLAIN]"}")

        try {
            val socket: Socket = if (useSSL) {
                val caCertPem = CERT_NTWK_CA
                val sslContext = createSslContextWithCaCert(caCertPem)
                val factory = sslContext.socketFactory
                val sslSocket = factory.createSocket(host, port) as SSLSocket

                _log.writeLog("Starting SSL handshake...")
                sslSocket.startHandshake()

                val session = sslSocket.session
                _log.writeLog("SSL handshake complete")
                _log.writeLog("Cipher suite: ${session.cipherSuite}")
                _log.writeLog("Protocol: ${session.protocol}")
                _log.writeLog("Peer Principal: ${session.peerPrincipal?.name}")
                sslSocket
            } else {
                Socket(host, port)
            }

            socket.soTimeout = timeout * 1000

            val out = socket.getOutputStream()
            val inp = socket.getInputStream()

            out.write(requestBytes)
            out.flush()
            requestHasBeenSent()

            val buffer = ByteArrayOutputStream()
            val temp = ByteArray(4096)

            try {

                val firstByte = inp.read()
                if (firstByte == -1) {
                    _log.writeLog("Connection closed before any data received")
                } else {
                    buffer.write(firstByte)

                    socket.soTimeout = readIdleTimeout

                    while (true) {
                        try {
                            val count = inp.read(temp)
                            if (count == -1) break
                            buffer.write(temp, 0, count)
                        } catch (e: SocketTimeoutException) {
                            break
                        }
                    }
                }
            } catch (e: Exception) {
                _log.writeLog("Exception during reading: ${e.message}")
            }

            out.close()
            inp.close()
            socket.close()

            val responseBytes = buffer.toByteArray()
            _log.writeLog("Total received: ${responseBytes.size} bytes")
            return@withContext responseBytes
        } catch (e: Throwable) {
            _log.writeLog("Network error: ${e.message}")
            return@withContext ByteArray(0)
        }
    }


    fun createSslContextWithCaCert(caCertPem: String): SSLContext {
        val certFactory = CertificateFactory.getInstance("X.509")
        val caInput = caCertPem.byteInputStream()
        val caCert = certFactory.generateCertificate(caInput)

        val keyStore = KeyStore.getInstance(KeyStore.getDefaultType())
        keyStore.load(null)
        keyStore.setCertificateEntry("caCert", caCert)

        val tmf = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
        tmf.init(keyStore)

        val sslContext = SSLContext.getInstance("TLS")
        sslContext.init(null, tmf.trustManagers, SecureRandom())
        return sslContext
    }
}