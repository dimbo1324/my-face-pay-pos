package com.pos.core.config

import android.content.Context
import com.google.gson.GsonBuilder
import com.pos.core.logger.Logger
import java.io.File
import java.io.FileInputStream
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.reflect.KClass
import kotlin.reflect.full.memberProperties

var CONFIG_CACHE : Config? = null

@Singleton
class ConfigUtils @Inject constructor(
    private val _context: Context,
    private val _log: Logger
    ){

    init {
        useDefaultCfg()
    }

    fun readConfig(): Config {
        _log.writeLog("readConfig")

        if(CONFIG_CACHE != null){
            return CONFIG_CACHE as Config
        }

        val gson = GsonBuilder().disableHtmlEscaping().create()

        val cfgFile = File(_context.filesDir,"config.json")
        if(cfgFile.exists()) {
            FileInputStream(cfgFile).use{
                val jsonConfig = it.readBytes().toString(Charsets.UTF_8)
                _log.writeLog("---CONFIG---\n$jsonConfig\n------------")
                CONFIG_CACHE = gson.fromJson(jsonConfig, Config::class.java)
                return CONFIG_CACHE as Config
            }

        }else{
            _log.writeLog("Config not found")
        }

        return Config()
    }

    fun saveConfig(config: Config){
        _log.writeLog("saveConfig")

        val gson = GsonBuilder().disableHtmlEscaping().create()
        val cfgFile = File(_context.filesDir,"config.json")

        val jsonConfig = gson.toJson(config)
        _log.writeLog("---CONFIG---\n$jsonConfig\n------------")

        _log.writeAudit(null,"ADMIN","New config saved:\n---CONFIG---\n" +
                "$jsonConfig\n" +
                "------------")

        CONFIG_CACHE = gson.fromJson(jsonConfig, Config::class.java)

        cfgFile.writeText(jsonConfig,Charsets.UTF_8)

    }

    fun useDefaultCfg(){
        _log.writeLog("useDefaultCfg")


        val cfgFile = File(_context.filesDir,"config.json")

        if(cfgFile.exists()){
            _log.writeLog("config already exist")
            return
        }

        val jsonConfig = DEFAULT_CONFIG

        cfgFile.writeText(jsonConfig,Charsets.UTF_8)
    }

}