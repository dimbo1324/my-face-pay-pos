package com.company.pos.data.network

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.security.cert.Certificate
import java.security.spec.ECGenParameterSpec
import timber.log.Timber

/** Result of generating or loading a hardware-backed terminal identity key with attestation. */
data class AttestedTerminalKey(
    val alias: String,
    val leafFingerprintHex: String,
    val certificateChainPem: String,
    val strongBoxBacked: Boolean,
)

/**
 * Generates an EC P-256 terminal identity key inside Android Keystore (StrongBox when available,
 * otherwise hardware TEE) with a server-issued attestation challenge, and exports the X.509
 * attestation certificate chain as PEM for gateway verification during terminal registration.
 */
class KeyAttestationProvider(
    private val keyStoreType: String = ANDROID_KEYSTORE,
) {
    fun generateAttestedKey(
        alias: String,
        attestationChallenge: ByteArray,
        preferStrongBox: Boolean = true,
    ): AttestedTerminalKey {
        require(alias.isNotBlank()) { "Key alias must not be blank" }
        require(attestationChallenge.isNotEmpty()) { "Attestation challenge must not be empty" }

        val strongBoxUsed = generateKeyPair(alias, attestationChallenge, preferStrongBox)
        val keyStore = KeyStore.getInstance(keyStoreType).apply { load(null) }
        val chain = keyStore.getCertificateChain(alias)
        require(!chain.isNullOrEmpty()) { "Android KeyStore returned no certificate chain for $alias" }

        return AttestedTerminalKey(
            alias = alias,
            leafFingerprintHex = sha256Hex(chain.first().encoded),
            certificateChainPem = encodeChainPem(chain),
            strongBoxBacked = strongBoxUsed,
        )
    }

    private fun generateKeyPair(
        alias: String,
        challenge: ByteArray,
        preferStrongBox: Boolean,
    ): Boolean {
        val generator = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, keyStoreType)
        if (preferStrongBox && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            try {
                generator.initialize(buildSpec(alias, challenge, useStrongBox = true))
                generator.generateKeyPair()
                return true
            } catch (error: Exception) {
                Timber.w(error, "StrongBox unavailable on device; falling back to hardware TEE")
            }
        }

        generator.initialize(buildSpec(alias, challenge, useStrongBox = false))
        generator.generateKeyPair()
        return false
    }

    private fun buildSpec(
        alias: String,
        challenge: ByteArray,
        useStrongBox: Boolean,
    ): KeyGenParameterSpec {
        val builder =
            KeyGenParameterSpec
                .Builder(alias, KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_VERIFY)
                .setAlgorithmParameterSpec(ECGenParameterSpec(EC_CURVE))
                .setDigests(KeyProperties.DIGEST_SHA256)
                .setAttestationChallenge(challenge)

        if (useStrongBox && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            builder.setIsStrongBoxBacked(true)
        }

        return builder.build()
    }

    companion object {
        const val ANDROID_KEYSTORE = "AndroidKeyStore"
        private const val EC_CURVE = "secp256r1"
        private const val PEM_LINE_LENGTH = 64

        fun sha256Hex(derBytes: ByteArray): String {
            val digest = MessageDigest.getInstance("SHA-256").digest(derBytes)
            return digest.joinToString(separator = "") { byte -> "%02x".format(byte) }
        }

        fun encodeChainPem(chain: Array<Certificate>): String =
            chain.joinToString(separator = "\n") { cert -> encodeCertPem(cert.encoded) } + "\n"

        fun encodeCertPem(derBytes: ByteArray): String {
            val base64 =
                java.util.Base64
                    .getEncoder()
                    .encodeToString(derBytes)
                    .chunked(PEM_LINE_LENGTH)
                    .joinToString(separator = "\n")
            return "-----BEGIN CERTIFICATE-----\n$base64\n-----END CERTIFICATE-----"
        }
    }
}
