package com.company.pos.di

import android.content.Context
import com.company.pos.ai.BiometricPipeline
import com.company.pos.data.network.ApiClient
import com.company.pos.data.repository.BiometricRepository
import com.company.pos.data.repository.BiometricRepositoryImpl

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
     */
    fun provideBiometricRepository(): BiometricRepository {
        return BiometricRepositoryImpl(ApiClient.biometricApi)
    }
}
