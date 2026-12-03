package com.pos.core.payment

import androidx.room.*

@Dao
interface OperationDao {

    @Query("SELECT COUNT(*)+1 FROM operation")
    suspend fun getId(): Long

    @Query("SELECT * FROM operation ORDER BY ID DESC")
    suspend fun getOperationAll(): List<Operation>

    @Query("SELECT * FROM operation WHERE ID = :id")
    suspend fun getOperationById(id: Long): Operation

    @Query("SELECT * FROM operation WHERE RRN = :rrn")
    suspend fun getOperationByRRN(rrn: String): Operation?

    @Insert
    suspend fun insertOperationList(operation: List<Operation>)
    @Insert
    suspend fun insertOperation(operation: Operation)


    @Query("delete from operation")
    suspend fun deleteOperationAll()
    @Delete
    suspend fun deleteOperation(operation: Operation)


    @Update
    fun updateOperation(operation: Operation)


    @Insert
    suspend fun insertAutoCancel(autoCancel: AutoCancel)

    @Query("delete from autocancel")
    suspend fun deleteAutoCancel()

    @Query("SELECT COUNT(*) FROM autocancel")
    suspend fun hasAutoCancel(): Int

    @Query("SELECT * FROM autocancel")
    suspend fun getAutoCancel(): AutoCancel
}