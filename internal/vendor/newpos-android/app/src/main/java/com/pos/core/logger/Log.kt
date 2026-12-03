package com.pos.core.logger

import androidx.room.Entity
import androidx.room.PrimaryKey
import java.time.LocalDateTime

@Entity
data class CommonLog(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    var timestamp: String,
    var text : String
)

@Entity
data class AuditLog(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    var timestamp: String,
    var user : String,
    var role : String,
    var text : String
)