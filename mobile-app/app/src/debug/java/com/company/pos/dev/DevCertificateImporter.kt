package com.company.pos.dev

import android.content.Context
import android.security.keystore.KeyProperties
import android.security.keystore.KeyProtection
import com.company.pos.data.network.DeviceTls
import java.io.File
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.KeyStoreException
import java.security.PrivateKey
import java.security.cert.Certificate
import timber.log.Timber

/** The terminal identity read from a PKCS#12 archive: its private key and certificate chain. */
class DeviceIdentity(
    val alias: String,
    val key: PrivateKey,
    val chain: List<Certificate>,
)

/** Where a [DeviceIdentity] is installed so that the mTLS handshake can use it. */
interface DeviceIdentityStore {
    @Throws(GeneralSecurityException::class, IOException::class)
    fun install(identity: DeviceIdentity)
}

/** Installs the identity into the Android Keystore; the key stays inside it from then on. */
class AndroidKeyStoreIdentityStore : DeviceIdentityStore {
    override fun install(identity: DeviceIdentity) {
        val keyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        val entry = KeyStore.PrivateKeyEntry(identity.key, identity.chain.toTypedArray())

        keyStore.setEntry(identity.alias, entry, protectionFor(identity.key))
    }

    private fun protectionFor(key: PrivateKey): KeyProtection {
        val builder =
            KeyProtection
                .Builder(KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_VERIFY)
                .setDigests(
                    KeyProperties.DIGEST_NONE,
                    KeyProperties.DIGEST_SHA256,
                    KeyProperties.DIGEST_SHA384,
                    KeyProperties.DIGEST_SHA512,
                )

        if (key.algorithm.equals(KeyProperties.KEY_ALGORITHM_RSA, ignoreCase = true)) {
            builder.setSignaturePaddings(
                KeyProperties.SIGNATURE_PADDING_RSA_PKCS1,
                KeyProperties.SIGNATURE_PADDING_RSA_PSS,
            )
        }

        return builder.build()
    }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
    }
}

/**
 * Debug builds only. Imports the developer's mTLS client certificate, produced by
 * `cargo xtask pki terminal <id>` and pushed with `adb`, from [directory] into the keystore
 * and then deletes the files, so the key material does not stay readable in the app's data.
 * Neither the password nor any key material is ever logged.
 */
class DevCertificateImporter(
    private val directory: File,
    private val identities: DeviceIdentityStore,
) {
    /** Returns true when an identity was installed; any problem is logged and leaves the files alone. */
    fun importIfPresent(): Boolean {
        val archive = File(directory, ARCHIVE_NAME)
        val passwordFile = File(directory, PASSWORD_NAME)

        if (!archive.isFile) {
            Timber.d("no dev terminal certificate to import")

            return false
        }

        if (!passwordFile.isFile) {
            Timber.w("dev terminal certificate found without its password file; nothing imported")

            return false
        }

        val password = readPassword(passwordFile) ?: return false

        return try {
            identities.install(load(archive, password))
            Timber.i("dev terminal certificate imported into the keystore: alias=%s", DeviceTls.CLIENT_KEY_ALIAS)
            delete(archive)
            delete(passwordFile)

            true
        } catch (error: GeneralSecurityException) {
            Timber.e(error, "dev terminal certificate import failed")

            false
        } catch (error: IOException) {
            Timber.e(error, "dev terminal certificate import failed")

            false
        } finally {
            password.fill(ERASED)
        }
    }

    private fun readPassword(file: File): CharArray? =
        try {
            file.readText(Charsets.UTF_8).trimEnd('\r', '\n').toCharArray()
        } catch (error: IOException) {
            Timber.e(error, "dev terminal certificate password file is unreadable")
            null
        }

    private fun load(
        archive: File,
        password: CharArray,
    ): DeviceIdentity {
        val store = KeyStore.getInstance(PKCS12)

        archive.inputStream().use { store.load(it, password) }

        val source =
            store.aliases().toList().firstOrNull { store.isKeyEntry(it) }
                ?: throw KeyStoreException("the archive holds no private key")
        val key =
            store.getKey(source, password) as? PrivateKey
                ?: throw KeyStoreException("the archive key is not a private key")
        val chain = store.getCertificateChain(source)?.toList().orEmpty()

        if (chain.isEmpty()) {
            throw KeyStoreException("the archive holds no certificate chain")
        }

        return DeviceIdentity(DeviceTls.CLIENT_KEY_ALIAS, key, chain)
    }

    private fun delete(file: File) {
        if (!file.delete()) {
            Timber.w("could not delete %s after the import; remove it by hand", file.name)
        }
    }

    companion object {
        const val ARCHIVE_NAME = "dev-terminal.p12"
        const val PASSWORD_NAME = "dev-terminal.p12.password"
        private const val PKCS12 = "PKCS12"
        private const val ERASED = '\u0000'
    }
}

/** Debug-build startup work; release builds carry an empty twin of this object. */
object DevStartup {
    fun run(context: Context) {
        DevCertificateImporter(context.filesDir, AndroidKeyStoreIdentityStore()).importIfPresent()
    }
}
