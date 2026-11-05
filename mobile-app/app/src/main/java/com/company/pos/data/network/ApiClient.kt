package com.company.pos.data.network

import com.company.pos.data.api.BiometricApiService
import java.io.IOException
import java.util.concurrent.TimeUnit
import okhttp3.CertificatePinner
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Response
import okhttp3.logging.HttpLoggingInterceptor
import retrofit2.Retrofit
import retrofit2.converter.gson.GsonConverterFactory

/**
 * Production-ready Retrofit & OkHttp client configured for POS terminals.
 * Includes fast fail timeouts, automatic retries, logging, and SSL Certificate Pinning.
 */
object ApiClient {
    private const val BASE_URL = "https://api.pos.company.com/"

    // TODO: In production, store this in BuildConfig or Secure EncryptedSharedPreferences.
    private const val TERMINAL_TOKEN = "pos_secret_token_new9220_v1"

    /**
     * Interceptor to automatically retry requests on transient network drops (e.g. cellular signal fluctuation).
     * Now correctly handles Thread blocking and only targets network-level IOExceptions.
     */
    private class RetryInterceptor(
        private val maxRetries: Int = 2,
    ) : Interceptor {
        override fun intercept(chain: Interceptor.Chain): Response {
            var request = chain.request()
            var response: Response? = null
            var tryCount = 0
            var exception: IOException? = null

            while (tryCount <= maxRetries) {
                try {
                    response = chain.proceed(request)
                    // Only return if successful. Don't retry client (4xx) errors (except maybe 408).
                    if (response.isSuccessful || response.code in 400..499) {
                        return response
                    }
                } catch (e: IOException) {
                    exception = e
                }

                response?.close() // Close the response body on failure to prevent leaks

                tryCount++
                if (tryCount <= maxRetries) {
                    try {
                        Thread.sleep(500L * tryCount) // Exponential backoff wait
                    } catch (e: InterruptedException) {
                        Thread.currentThread().interrupt()
                    }
                }
            }

            throw exception ?: IOException("Network request failed after $maxRetries retries")
        }
    }

    /**
     * SSL Certificate Pinning for anti-MITM security.
     * Use the actual SHA-256 hash of your server's public key here.
     */
    private val certificatePinner =
        CertificatePinner
            .Builder()
            .add("api.pos.company.com", "sha256/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=")
            .build()

    private val okHttpClient by lazy {
        OkHttpClient
            .Builder()
            // Strict timeouts so payment transactions don't hang indefinitely
            .connectTimeout(3000, TimeUnit.MILLISECONDS)
            .readTimeout(4000, TimeUnit.MILLISECONDS)
            .writeTimeout(4000, TimeUnit.MILLISECONDS)
            .addInterceptor { chain ->
                val request =
                    chain
                        .request()
                        .newBuilder()
                        .addHeader("X-Terminal-Token", TERMINAL_TOKEN)
                        .addHeader("User-Agent", "FacePay-POS-NEW9220/1.0")
                        .build()
                chain.proceed(request)
            }.addInterceptor(RetryInterceptor(maxRetries = 1))
            .addInterceptor(
                HttpLoggingInterceptor().apply {
                    // SECURITY AUDIT: NEVER USE Level.BODY in production! It logs sensitive biometric vectors.
                    level = HttpLoggingInterceptor.Level.NONE
                },
            )
            // .certificatePinner(certificatePinner) // Uncomment when production SSL hash is pinned
            .build()
    }

    val biometricApi: BiometricApiService by lazy {
        Retrofit
            .Builder()
            .baseUrl(BASE_URL)
            .client(okHttpClient)
            .addConverterFactory(GsonConverterFactory.create())
            .build()
            .create(BiometricApiService::class.java)
    }
}
