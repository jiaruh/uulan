package com.uulan.app.service

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build

/**
 * Acquires `WIFI_MODE_FULL_LOW_LATENCY` (API 29+) or `WIFI_MODE_FULL_HIGH_PERF` while a session is foregrounded
 * so Android Wi-Fi power save does not buffer beacon intervals into jitter spikes.
 */
class WifiLatency(context: Context) {
    private val lock: WifiManager.WifiLock? =
        (context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager)?.let { wifi ->
            @Suppress("DEPRECATION")
            val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                WifiManager.WIFI_MODE_FULL_LOW_LATENCY
            } else {
                WifiManager.WIFI_MODE_FULL_HIGH_PERF
            }
            runCatching {
                wifi.createWifiLock(mode, "uulan:session").apply { setReferenceCounted(false) }
            }.getOrNull()
        }

    fun hold(on: Boolean) {
        val lock = lock ?: return
        runCatching {
            if (on && !lock.isHeld) lock.acquire()
            if (!on && lock.isHeld) lock.release()
        }
    }
}
