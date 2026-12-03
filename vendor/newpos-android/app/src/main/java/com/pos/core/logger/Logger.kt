package com.pos.core.logger

import android.content.Context
import android.util.Log
import com.pos.core.TMS.TMS
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import java.io.File
import java.text.SimpleDateFormat
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.Date
import java.util.Locale
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
class Logger @Inject constructor(
    private val context: Context,
    private val database: LogDatabase
    ) {

    private val MAX_LOGS = 200000
    private val scope = CoroutineScope(Dispatchers.IO + SupervisorJob())
    private val logDao = database.LogDao()

    private var tms : TMS? = null

    fun setTMS(_tms : TMS){
        tms = _tms
    }

    private fun getTimestamp(): String {
        val formatter = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss.SSSSSS")
        return LocalDateTime.now().format(formatter)
    }

    fun writeLog(text: String) {
        Log.d("POSTERMINAL", text)

        scope.launch {
            logDao.insertLog(
                CommonLog(
                    timestamp = getTimestamp(),
                    text = text
                )
            )

            val totalLogs = logDao.getCommonLogCount()
            if (totalLogs > MAX_LOGS) {
                val excess = totalLogs - MAX_LOGS
                logDao.deleteOldCommonLogs(excess)
            }
        }
    }

    fun writeAudit(user: String?, role: String, text: String) {
        val timestamp = getTimestamp()
        val logEntry = "[$timestamp][${user ?: tms?.currentUser}][$role][$text]"
        writeLog("AUDIT: $logEntry")

        scope.launch {
            logDao.insertAuditLog(
                AuditLog(
                    timestamp = timestamp,
                    user = user ?: tms?.currentUser ?: "-",
                    role = role,
                    text = text
                )
            )

            val totalLogs = logDao.getAuditLogCount()
            if (totalLogs > MAX_LOGS) {
                val excess = totalLogs - MAX_LOGS
                logDao.deleteOldAuditLogs(excess)
            }
        }
    }

    suspend fun getCommonLogs() : List<CommonLog> {
        return logDao.getCommonLog()
    }

    suspend fun getAuditLogs() : List<AuditLog> {
        return logDao.getAuditLog()
    }

    suspend fun getCommonLogsBetween(from: String, to: String): List<CommonLog> {
        return logDao.getCommonLogBetween(from, to)
    }

    suspend fun getAuditLogsBetween(from: String, to: String): List<AuditLog> {
        return logDao.getAuditLogBetween(from, to)
    }
}