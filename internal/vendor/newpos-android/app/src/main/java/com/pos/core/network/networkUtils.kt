package com.pos.core.network

import android.Manifest
import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.wifi.ScanResult
import android.net.wifi.WifiManager
import android.util.Log
import com.pos.log
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.net.URL

class NetworkUtils(private val context: Context) {


    suspend fun getExternalIp(): String? {
        return withContext(Dispatchers.IO) {
            try {
                val response = URL("https://api64.ipify.org").readText().trim()
                response
            } catch (e: Exception) {
                log.writeLog( "IP request error: ${e.message}")
                null
            }
        }
    }


    fun getWifiNetworks(): List<Triple<String, String, Int>> {
        val wifiManager = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        if (wifiManager == null) {
            log.writeLog("WiFiManager Unavailable")
            return emptyList()
        }

        if (!wifiManager.isWifiEnabled) {
            log.writeLog("Wi-Fi disabled")
            return emptyList()
        }

        val scanResults: List<ScanResult> = wifiManager.scanResults
        return scanResults.map { Triple(it.BSSID, it.SSID ?: "Unknown", it.level) }
    }


    fun isInternetAvailable(): Boolean {
        val connectivityManager = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val network = connectivityManager.activeNetwork ?: return false
        val capabilities = connectivityManager.getNetworkCapabilities(network) ?: return false
        return capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }
}