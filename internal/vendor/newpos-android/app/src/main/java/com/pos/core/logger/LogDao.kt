package com.pos.core.logger

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.Query


@Dao
interface LogDao {

    @Insert
    suspend fun insertLog(log: CommonLog)

    @Insert
    suspend fun insertAuditLog(log: AuditLog)

    @Query("SELECT COUNT(*) FROM CommonLog")
    suspend fun getCommonLogCount(): Int

    @Query("SELECT COUNT(*) FROM AuditLog")
    suspend fun getAuditLogCount(): Int

    @Query("DELETE FROM CommonLog WHERE id IN (SELECT id FROM CommonLog ORDER BY timestamp ASC LIMIT :count)")
    suspend fun deleteOldCommonLogs(count: Int)

    @Query("DELETE FROM AuditLog WHERE id IN (SELECT id FROM AuditLog ORDER BY timestamp ASC LIMIT :count)")
    suspend fun deleteOldAuditLogs(count: Int)

    @Query("SELECT * FROM CommonLog ORDER BY ID ASC")
    suspend fun getCommonLog(): List<CommonLog>

    @Query("SELECT * FROM AuditLog ORDER BY ID ASC")
    suspend fun getAuditLog(): List<AuditLog>

    @Query("SELECT * FROM CommonLog WHERE timestamp BETWEEN :from AND :to ORDER BY ID ASC")
    suspend fun getCommonLogBetween(from: String, to: String): List<CommonLog>

    @Query("SELECT * FROM AuditLog WHERE timestamp BETWEEN :from AND :to ORDER BY ID ASC")
    suspend fun getAuditLogBetween(from: String, to: String): List<AuditLog>
}