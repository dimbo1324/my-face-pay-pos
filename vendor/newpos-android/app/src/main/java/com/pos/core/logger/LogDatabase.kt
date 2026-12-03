package com.pos.core.logger

import android.content.Context
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.TypeConverters
import com.pos.core.payment.Converters
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asExecutor

@Database(entities = [CommonLog::class, AuditLog::class], version = 1)
@TypeConverters(Converters::class)
abstract class LogDatabase : RoomDatabase() {

    abstract fun LogDao(): LogDao

    companion object {
        fun createDatabase(context: Context): LogDatabase {
            val queryExecutor = Dispatchers.IO.asExecutor()
            return Room
                .databaseBuilder(context, LogDatabase::class.java, "logs.db")
                .setTransactionExecutor(queryExecutor)
                .setQueryExecutor(queryExecutor)
                .build()
        }
    }
}