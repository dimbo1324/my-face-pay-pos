package com.company.pos.data.network

import com.company.pos.data.api.GatewayHeaders
import com.company.pos.data.api.TerminalApi
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.cert.CertificateException
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import java.time.Instant
import java.util.concurrent.TimeUnit
import javax.net.ssl.KeyManager
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager
import okhttp3.CertificatePinner
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response
import retrofit2.Retrofit
import retrofit2.converter.gson.GsonConverterFactory
import timber.log.Timber

/** Everything the HTTP client needs from the build configuration; nothing here is a secret. */
data class ApiConfig(
    val baseUrl: String,
    val userAgent: String,
    val connectTimeoutMs: Long,
    val callTimeoutMs: Long,
    val certificatePins: List<String>,
    val requireClientCertificate: Boolean,
    val gatewayCaPem: String = "",
) {
    init {
        CertificatePins.requireValid(certificatePins)
        GatewayCa.requireValid(gatewayCaPem)
    }
}

/** Shape and plausibility check of configured `sha256/<base64>` pins; a placeholder is refused. */
object CertificatePins {
    const val PIN_PREFIX = "sha256/"
    private val SHAPE = Regex("^sha256/[A-Za-z0-9+/]{42}[AEIMQUYcgkosw048]=$")
    private const val MIN_DISTINCT_CHARACTERS = 12

    fun isValid(pin: String): Boolean =
        SHAPE.matches(pin) && pin.removePrefix(PIN_PREFIX).toSet().size >= MIN_DISTINCT_CHARACTERS

    fun requireValid(pins: List<String>) {
        pins.forEach { require(isValid(it)) { "Certificate pin is not a plausible SHA-256 pin" } }
    }
}

/**
 * The CA that signs the gateway certificate, as a PEM bundle from the build configuration. A
 * private PKI (the stand's `cargo xtask pki`, the bank's own CA) is not in the system trust
 * store of a POS terminal that cannot be rooted, and the certificate pin only narrows trust
 * after the chain has been verified, so without this the handshake always fails. It is a public
 * certificate, not a secret. Blank means: trust the system store.
 */
object GatewayCa {
    const val CERT_TYPE_X509 = "X.509"

    fun requireValid(pem: String) {
        if (pem.isBlank()) {
            return
        }

        require(certificates(pem).isNotEmpty()) { "The gateway CA bundle holds no certificate" }
    }

    internal fun certificates(pem: String) =
        try {
            CertificateFactory
                .getInstance(CERT_TYPE_X509)
                .generateCertificates(pem.byteInputStream())
                .toList()
        } catch (error: CertificateException) {
            throw IllegalArgumentException("The gateway CA bundle is not a PEM certificate bundle", error)
        }
}

/**
 * Builds the HTTP client of the terminal API.
 *
 * The terminal is identified by its client certificate (mTLS); the private key lives in the
 * Android Keystore and never in the APK. The gateway certificate is pinned from configuration.
 * A request is never retried here: its nonce is single-use, so a retry would be refused as a
 * replay; the cashier or customer starts a new attempt instead. Request and response bodies
 * are never logged: they carry biometric data.
 */
class ApiClient(
    private val config: ApiConfig,
) {
    private val retrofit: Retrofit by lazy {
        Retrofit
            .Builder()
            .baseUrl(config.baseUrl)
            .client(httpClient())
            .addConverterFactory(GsonConverterFactory.create())
            .build()
    }

    val terminalApi: TerminalApi by lazy { retrofit.create(TerminalApi::class.java) }

    /** Another interface over the same connection settings (TLS identity, pins, timeouts). */
    fun <T> create(service: Class<T>): T = retrofit.create(service)

    internal fun httpClient(): OkHttpClient {
        val builder =
            OkHttpClient
                .Builder()
                .connectTimeout(config.connectTimeoutMs, TimeUnit.MILLISECONDS)
                .readTimeout(config.callTimeoutMs, TimeUnit.MILLISECONDS)
                .writeTimeout(config.callTimeoutMs, TimeUnit.MILLISECONDS)
                .callTimeout(config.callTimeoutMs, TimeUnit.MILLISECONDS)
                .retryOnConnectionFailure(false)
                .followRedirects(false)
                .followSslRedirects(false)
                .addInterceptor(HeadersInterceptor(config.userAgent))
                .addInterceptor(TimingInterceptor())

        if (config.certificatePins.isNotEmpty()) {
            val pinner = CertificatePinner.Builder()
            val host = config.baseUrl.toHttpUrl().host

            config.certificatePins.forEach { pinner.add(host, it) }
            builder.certificatePinner(pinner.build())
        }

        val tls = DeviceTls.create(config.gatewayCaPem)

        check(tls != null || !config.requireClientCertificate) {
            "The device TLS identity is unavailable; refusing to build a client without a client certificate"
        }

        // Without a device identity (a debug build before the dev certificate is imported) the
        // gateway CA must still be trusted, or the handshake fails before the gateway can say
        // that it wants a client certificate.
        (tls ?: DeviceTls.trustOnly(config.gatewayCaPem))?.let { builder.sslSocketFactory(it.first, it.second) }

        return builder.build()
    }

    /** Adds the client identification headers. */
    internal class HeadersInterceptor(
        private val userAgent: String,
    ) : Interceptor {
        override fun intercept(chain: Interceptor.Chain): Response =
            chain.proceed(
                chain
                    .request()
                    .newBuilder()
                    .header(GatewayHeaders.USER_AGENT, userAgent)
                    .header(GatewayHeaders.ACCEPT, GatewayHeaders.ACCEPT_JSON)
                    .build(),
            )
    }

    /** Logs method, path, status and duration of every call, never headers or bodies. */
    internal class TimingInterceptor : Interceptor {
        override fun intercept(chain: Interceptor.Chain): Response {
            val request = chain.request()
            val started = System.nanoTime()
            val response = chain.proceed(request)
            val elapsedMs = TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - started)

            Timber.i("http %s %s -> %d in %d ms", request.method, request.url.encodedPath, response.code, elapsedMs)

            return response
        }
    }
}

/**
 * TLS material of the terminal: the device key and certificate from the Android Keystore for
 * mTLS, and the system trust store for the server. Without a keystore entry the handshake
 * carries no client certificate and the gateway refuses it, which fails closed.
 */
internal object DeviceTls {
    private const val KEYSTORE = "AndroidKeyStore"
    private const val TLS_PROTOCOL = "TLS"
    private const val GATEWAY_CA_ALIAS_PREFIX = "gateway-ca-"

    /**
     * Keystore alias of the terminal identity. The key manager below offers whatever single
     * identity the keystore holds, so this name is only how the identity is installed
     * (the debug-only importer) and found again, not a selector.
     */
    const val CLIENT_KEY_ALIAS = "facepay-terminal"

    /** Whether the terminal identity (the key and certificate for mTLS) is in the Keystore. */
    fun hasIdentity(): Boolean =
        try {
            KeyStore.getInstance(KEYSTORE).apply { load(null) }.containsAlias(CLIENT_KEY_ALIAS)
        } catch (error: GeneralSecurityException) {
            false
        } catch (error: IOException) {
            false
        }

    /** The end of validity of the terminal's certificate, or null when there is no identity. */
    fun certificateNotAfter(): Instant? =
        try {
            val certificate =
                KeyStore
                    .getInstance(KEYSTORE)
                    .apply { load(null) }
                    .getCertificate(CLIENT_KEY_ALIAS) as? X509Certificate

            certificate?.notAfter?.toInstant()
        } catch (error: GeneralSecurityException) {
            Timber.w("terminal certificate unreadable: %s", error.javaClass.simpleName)
            null
        } catch (error: IOException) {
            Timber.w("terminal certificate unreadable: %s", error.javaClass.simpleName)
            null
        }

    /**
     * The server trust: the CA of `gatewayCaPem` when one is configured, and then only that CA,
     * otherwise the system store. A configured CA that is not usable never falls back to the
     * system store.
     */
    internal fun trustManager(gatewayCaPem: String): X509TrustManager {
        val store: KeyStore? =
            if (gatewayCaPem.isBlank()) {
                null
            } else {
                KeyStore.getInstance(KeyStore.getDefaultType()).apply {
                    load(null, null)
                    GatewayCa.certificates(gatewayCaPem).forEachIndexed { index, certificate ->
                        setCertificateEntry("$GATEWAY_CA_ALIAS_PREFIX$index", certificate)
                    }
                }
            }

        return TrustManagerFactory
            .getInstance(TrustManagerFactory.getDefaultAlgorithm())
            .apply { init(store) }
            .trustManagers
            .filterIsInstance<X509TrustManager>()
            .first()
    }

    /** Trust for the server only, for a client that has no device identity; null if no CA is configured. */
    fun trustOnly(gatewayCaPem: String): Pair<SSLSocketFactory, X509TrustManager>? =
        if (gatewayCaPem.isBlank()) {
            null
        } else {
            val trust = trustManager(gatewayCaPem)

            SSLContext.getInstance(TLS_PROTOCOL).apply { init(null, arrayOf(trust), null) }.socketFactory to trust
        }

    fun create(gatewayCaPem: String = ""): Pair<SSLSocketFactory, X509TrustManager>? =
        try {
            val keyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }
            val keys: Array<KeyManager> =
                KeyManagerFactory
                    .getInstance(KeyManagerFactory.getDefaultAlgorithm())
                    .apply { init(keyStore, null) }
                    .keyManagers
            val trust = trustManager(gatewayCaPem)
            val context = SSLContext.getInstance(TLS_PROTOCOL).apply { init(keys, arrayOf(trust), null) }

            context.socketFactory to trust
        } catch (error: GeneralSecurityException) {
            Timber.e(error, "device TLS identity is unavailable; requests will carry no client certificate")
            null
        } catch (error: IOException) {
            Timber.e(error, "device TLS identity is unavailable; requests will carry no client certificate")
            null
        } catch (error: NoSuchElementException) {
            Timber.e(error, "the system has no X509 trust manager")
            null
        }
}
