package com.company.pos.di

import android.content.Context
import com.company.pos.BuildConfig
import com.company.pos.ai.BiometricPipeline
import com.company.pos.data.network.ApiClient
import com.company.pos.data.repository.BiometricRepository
import com.company.pos.data.repository.BiometricRepositoryImpl
import com.company.pos.data.repository.FakeBiometricRepository
import com.company.pos.domain.AmountProvider
import com.company.pos.domain.DemoAmountProvider

/**
 * Lightweight manual Dependency Injection container for the POS application.
 * Replaces direct instantiations to improve testability and respect Clean Architecture.
 */
object AppModule {

    @Volatile
    private var pipelineInstance: BiometricPipeline? = null

    /**
     * Provides a singleton instance of the BiometricPipeline.
     */
    fun provideBiometricPipeline(context: Context): BiometricPipeline {
        return pipelineInstance ?: synchronized(this) {
            pipelineInstance ?: BiometricPipeline(context.applicationContext).also { pipelineInstance = it }
        }
    }

    /**
     * Provides the BiometricRepository implementation.
     * The fake backend is allowed only in debug builds.
     */
    fun provideBiometricRepository(): BiometricRepository {
        check(!(BuildConfig.USE_FAKE_BACKEND && !BuildConfig.DEBUG)) {
            "Fake backend must never be used in release builds"
        }
        return if (BuildConfig.USE_FAKE_BACKEND) {
            FakeBiometricRepository()
        } else {
            BiometricRepositoryImpl(ApiClient.biometricApi)
        }
    }

    fun provideAmountProvider(): AmountProvider = DemoAmountProvider()
}