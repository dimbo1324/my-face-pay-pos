package com.pos.core.payment

import android.content.Context
import androidx.room.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asExecutor
import java.text.SimpleDateFormat
import java.time.LocalDateTime

@Database(entities = [Operation::class, AutoCancel::class], version = 1)
@TypeConverters(Converters::class)
abstract class OperationDatabase : RoomDatabase() {

    abstract fun operationDao(): OperationDao

    companion object {
        fun createDatabase(context: Context): OperationDatabase {
            val queryExecutor = Dispatchers.IO.asExecutor()
            return Room
                .databaseBuilder(context, OperationDatabase::class.java, "operations.db")
                .setTransactionExecutor(queryExecutor)
                .setQueryExecutor(queryExecutor)
                .build()
        }
    }
}

class Converters {
    @TypeConverter
    fun fromTimestamp(value: String?): LocalDateTime? {
        return value?.let { LocalDateTime.parse(it) }
    }

    @TypeConverter
    fun dateToTimestamp(date: LocalDateTime?): String? {
        return date?.toString()
    }
}