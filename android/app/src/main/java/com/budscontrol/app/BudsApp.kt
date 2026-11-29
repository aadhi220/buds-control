package com.budscontrol.app

import android.Manifest
import android.app.Application
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.util.Log

/** Holds the one link to the buds for the whole process: activity, service and tile share it. */
class BudsApp : Application() {
    val link by lazy { BudsLink(this) }

    fun hasBluetoothPermission() =
        checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED

    /** Start the background service (which starts the link). Needs the Bluetooth permission. */
    fun startBackground(): Boolean {
        if (!hasBluetoothPermission()) return false
        return try {
            startForegroundService(Intent(this, BudsService::class.java))
            true
        } catch (e: Exception) { // e.g. background-start restrictions
            Log.w("BudsApp", "could not start service: $e")
            false
        }
    }

    companion object {
        fun of(context: Context) = context.applicationContext as BudsApp
    }
}
