package com.company.pos.di

import android.content.Context
import com.company.pos.BuildConfig
import com.company.pos.ai.BiometricPipeline
import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.data.network.ApiClient
import com.company.pos.data.repository.BiometricRepository
import com.company.pos.data.repository.BiometricRepositoryImpl
import com.company.pos.data.repository.FakeBiometricRepository
import com.company.pos.data.repository.TerminalIdentity
import com.company.pos.data.settings.SettingsStore
import com.company.pos.data.settings.SharedPreferencesSettingsStore

/** Build-time configuration of one terminal build. */
data class AppConfig(
    val backendUrl: String,
    val terminalId: String,
    val merchantId: String,
    val useFakeBackend: Boolean,
    val isDebug: Boolean,
    val versionName: String,
) {
    init {
        require(!(useFakeBackend && !isDebug)) { "The fake backend must never ship in a release build" }
    }

    companion object {
        fun fromBuildConfig(): AppConfig =
            AppConfig(
                backendUrl = BuildConfig.BACKEND_URL,
                terminalId = BuildConfig.TERMINAL_ID,
                merchantId = BuildConfig.MERCHANT_ID,
                useFakeBackend = BuildConfig.USE_FAKE_BACKEND,
                isDebug = BuildConfig.DEBUG,
                versionName = BuildConfig.VERSION_NAME,
            )
    }
}

/** Manual dependency container; one per process, owned by `PosApplication`. */
class AppContainer(
    private val context: Context,
    val config: AppConfig,
) {
    val settingsStore: SettingsStore by lazy {
        SharedPreferencesSettingsStore(
            context.getSharedPreferences(SharedPreferencesSettingsStore.FILE_NAME, Context.MODE_PRIVATE),
        )
    }

    val biometricRepository: BiometricRepository by lazy {
        if (config.useFakeBackend) {
            FakeBiometricRepository()
        } else {
            BiometricRepositoryImpl(
                apiService = ApiClient(config.backendUrl, "FacePay-POS/${config.versionName}").biometricApi,
                identity = TerminalIdentity(config.terminalId, config.merchantId),
            )
        }
    }

    val faceProcessor: FaceFrameProcessor by lazy { BiometricPipeline(context) }
}
