package com.company.pos.data.network

/**
 * Sealed wrapper for handling network API states, errors, timeouts, and connectivity issues.
 */
sealed interface NetworkResult<out T> {
    data class Success<out T>(
        val data: T,
    ) : NetworkResult<T>

    data class ApiError(
        val code: Int,
        val message: String,
    ) : NetworkResult<Nothing>

    data class NetworkError(
        val exception: Throwable,
    ) : NetworkResult<Nothing>

    data object Timeout : NetworkResult<Nothing>
}
