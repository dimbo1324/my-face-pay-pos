package com.pos


import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.annotation.NonNull
import androidx.appcompat.app.AppCompatActivity
import androidx.compose.material3.Surface
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import com.bumptech.glide.Glide
import com.bumptech.glide.Registry
import com.bumptech.glide.annotation.GlideModule
import com.bumptech.glide.module.AppGlideModule
import com.pos.core.Common
import com.pos.core.logger.Logger
import com.pos.newUI.AppInit
import com.pos.newUI.PosAppTheme
import android.Manifest

var common : Common ?= null
lateinit var log : Logger


class MainActivity : AppCompatActivity() {

    private val LOCATION_PERMISSION_REQUEST_CODE = 1001

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        checkAndRequestPermissions(this)

        common = Common(this)
        log = common!!.core.getLogger()


        setContent {
            PosAppTheme {
                Surface {
                    AppInit()
                }
            }
        }

    }


    fun checkAndRequestPermissions(context: Context): Boolean {
        val permissions = arrayOf(Manifest.permission.ACCESS_FINE_LOCATION)

        val missingPermissions = permissions.filter {
            ContextCompat.checkSelfPermission(context, it) != PackageManager.PERMISSION_GRANTED
        }

        return if (missingPermissions.isNotEmpty()) {
            ActivityCompat.requestPermissions(context as Activity, missingPermissions.toTypedArray(), LOCATION_PERMISSION_REQUEST_CODE)
            false
        } else {
            true
        }
    }
}
