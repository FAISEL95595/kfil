package org.kfil.android

import android.app.ActivityManager
import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import android.os.Environment
import org.kfil.shared.Core
import org.kfil.shared.Settings
import uniffi.kfil_ffi.FfiDevice
import java.io.File

class App : Application() {
    override fun onCreate() {
        super.onCreate()
        instance = this
        if (Build.VERSION.SDK_INT >= 26) {
            val nm = getSystemService(NotificationManager::class.java)
            nm.createNotificationChannel(NotificationChannel(CHANNEL, getString(R.string.app_name), NotificationManager.IMPORTANCE_LOW))
        }
    }

    companion object {
        const val CHANNEL = "scan"
        lateinit var instance: App
            private set

        @Volatile
        private var coreRef: Core? = null

        fun core(ctx: Context): Core {
            coreRef?.let { return it }
            synchronized(this) {
                coreRef?.let { return it }
                val c = Core(ctx.filesDir, AndroidDecoder(ctx.applicationContext), null)
                c.device = device(ctx)
                c.loadSettings(Settings(roots = listOf(Environment.getExternalStorageDirectory().path)))
                coreRef = c
                return c
            }
        }

        private fun device(ctx: Context): FfiDevice {
            val am = ctx.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
            val mi = ActivityManager.MemoryInfo()
            am.getMemoryInfo(mi)
            val cores = Runtime.getRuntime().availableProcessors()
            val freqs = (0 until cores).mapNotNull { i ->
                runCatching { File("/sys/devices/system/cpu/cpu$i/cpufreq/cpuinfo_max_freq").readText().trim().toLong() }.getOrNull()
            }
            val big = if (freqs.isEmpty()) cores else freqs.count { it >= freqs.max() * 0.8 }
            return FfiDevice(cores.toUInt(), big.toUInt(), (mi.totalMem / (1024 * 1024)).toULong(), am.isLowRamDevice, false, true)
        }
    }
}
