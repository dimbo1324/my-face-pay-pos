package com.company.pos.data.network

import com.company.pos.data.api.BiometricApiService
import java.io.IOException
import java.util.concurrent.TimeUnit
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response
import retrofit2.Retrofit
import retrofit2.converter.gson.GsonConverterFactory
import timber.log.Timber

/**
 * Builds the HTTP client of the terminal API.
 *
 * Terminal authentication (mTLS with a per-device key) and certificate pinning arrive in
 * ROADMAP stage S7 together with the gateway; until then no credential is shipped in the
 * APK. Request and response bodies are never logged: they carry biometric data.
 */
class ApiClient(
    private val baseUrl: String,
    private val userAgent: String,
    private val maxRetries: Int = DEFAULT_RETRIES,
    private val retryDelayMs: Long = DEFAULT_RETRY_DELAY_MS,
) {
    val biometricApi: BiometricApiService by lazy {
        Retrofit
            .Builder()
            .baseUrl(baseUrl)
            .client(httpClient())
            .addConverterFactory(GsonConverterFactory.create())
            .build()
            .create(BiometricApiService::class.java)
    }

    internal fun httpClient(): OkHttpClient =
        OkHttpClient
            .Builder()
            .connectTimeout(CONNECT_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            .readTimeout(IO_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            .writeTimeout(IO_TIMEOUT_MS, TimeUnit.MILLISECONDS)
            .addInterceptor(HeadersInterceptor(userAgent))
            .addInterceptor(RetryInterceptor(maxRetries, retryDelayMs))
            .addInterceptor(TimingInterceptor())
            .build()

    /** Adds the client identification headers. */
    internal class HeadersInterceptor(
        private val userAgent: String,
    ) : Interceptor {
        override fun intercept(chain: Interceptor.Chain): Response =
            chain.proceed(
                chain
                    .request()
                    .newBuilder()
                    .header("User-Agent", userAgent)
                    .header("Accept", "application/json")
                    .build(),
            )
    }

    /** Retries transport failures and 5xx responses with linear back-off; never 4xx. */
    internal class RetryInterceptor(
        private val maxRetries: Int,
        private val retryDelayMs: Long,
    ) : Interceptor {
        override fun intercept(chain: Interceptor.Chain): Response {
            var lastError: IOException? = null

            for (attempt in 0..maxRetries) {
                if (attempt > 0) {
                    Thread.sleep(retryDelayMs * attempt)
                    Timber.w("retrying %s, attempt %d", chain.request().url.encodedPath, attempt)
                }

                try {
                    val response = chain.proceed(chain.request())

                    if (response.code < SERVER_ERROR || attempt == maxRetries) {
                        return response
                    }

                    response.close()
                } catch (error: IOException) {
                    lastError = error
                }
            }

            throw lastError ?: IOException("request failed after $maxRetries retries")
        }
    }

    /** Logs method, path, status and duration of every call — never headers or bodies. */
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

    private companion object {
        const val CONNECT_TIMEOUT_MS = 3_000L
        const val IO_TIMEOUT_MS = 4_000L
        const val DEFAULT_RETRIES = 1
        const val DEFAULT_RETRY_DELAY_MS = 400L
        const val SERVER_ERROR = 500
    }
}
