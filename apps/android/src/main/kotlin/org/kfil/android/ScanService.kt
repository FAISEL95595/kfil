package org.kfil.android

import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.os.BatteryManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.kfil.shared.Fmt
import org.kfil.shared.L
import java.util.concurrent.TimeUnit

class ScanService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private var loop: Job? = null
    private var wake: PowerManager.WakeLock? = null
    private var autoPaused = false
    private var throttled = false
    private var thermal: Any? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val core = App.core(this)
        when (intent?.action) {
            ACTION_PAUSE -> { autoPaused = false; core.pause() }
            ACTION_RESUME -> { autoPaused = false; core.resume() }
            ACTION_STOP -> { core.cancel(); finish(); return START_NOT_STICKY }
            else -> {
                (getSystemService(Context.NOTIFICATION_SERVICE) as android.app.NotificationManager).cancel(NOTIFY_ID + 2)
                if (!core.running()) runCatching { core.start() }.onFailure {
                    android.util.Log.e("kfil", "start failed", it)
                    finish()
                    return START_NOT_STICKY
                }
            }
        }
        goForeground()
        if (loop?.isActive != true) {
            loop = scope.launch { watch() }
            registerConditions()
        }
        return START_STICKY
    }

    private fun goForeground() {
        val n = notification()
        if (Build.VERSION.SDK_INT >= 29) {
            ServiceCompat.startForeground(this, NOTIFY_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            startForeground(NOTIFY_ID, n)
        }
        if (wake == null) {
            wake = (getSystemService(Context.POWER_SERVICE) as PowerManager).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "kfil:scan").apply { acquire(6 * 3600 * 1000L) }
        }
    }

    private suspend fun watch() {
        val core = App.core(this)
        core.watch()
        while (scope.isActive) {
            val st = core.engine.status()
            val nm = getSystemService(Context.NOTIFICATION_SERVICE) as android.app.NotificationManager
            nm.notify(NOTIFY_ID, notification())
            if (st.state != "running" && st.state != "paused") {
                if (st.state == "done") core.refresh()
                finish(st)
                return
            }
            delay(1000)
        }
    }

    private fun pi(action: String, code: Int): PendingIntent =
        PendingIntent.getService(this, code, Intent(this, ScanService::class.java).setAction(action), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

    private fun notification(): Notification {
        val st = App.core(this).engine.status()
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val b = NotificationCompat.Builder(this, App.CHANNEL)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle(L.appName + " · " + L.state(st.state))
            .setContentText(L.phase(st.phase) + (if (st.total > 0u) " · " + Fmt.iso("${st.done}/${st.total}") else "") + (st.etaS?.let { " · ${L.eta} ${Fmt.span(it)}" } ?: ""))
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(open)
        val frac = if (st.total > 0u) st.done.toDouble() / st.total.toDouble() else 0.0
        b.setProgress(1000, (((st.phaseIndex.toDouble() + frac) / st.phases.toDouble()) * 1000).toInt(), false)
        if (st.state == "paused") b.addAction(0, L.resume, pi(ACTION_RESUME, 2)) else b.addAction(0, L.pause, pi(ACTION_PAUSE, 1))
        b.addAction(0, L.stop, pi(ACTION_STOP, 3))
        return b.build()
    }

    private val battery = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) = evaluate(i)
    }

    private fun registerConditions() {
        registerReceiver(battery, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        if (Build.VERSION.SDK_INT >= 29) {
            val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
            val l = PowerManager.OnThermalStatusChangedListener { evaluate(null) }
            pm.addThermalStatusListener(l)
            thermal = l
        }
    }

    private fun evaluate(batteryIntent: Intent?) {
        val core = App.core(this)
        val s = core.settings.value
        val bi = batteryIntent ?: registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        val status = bi?.getIntExtra(BatteryManager.EXTRA_STATUS, -1) ?: -1
        val present = bi?.getBooleanExtra(BatteryManager.EXTRA_PRESENT, true) ?: false
        val plugged = (bi?.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) ?: 0) != 0
        val charging = !present || plugged || status == BatteryManager.BATTERY_STATUS_CHARGING || status == BatteryManager.BATTERY_STATUS_FULL
        val raw = bi?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: -1
        val level = if (!present || raw < 0) 100 else raw * 100 / (bi?.getIntExtra(BatteryManager.EXTRA_SCALE, 100) ?: 100).coerceAtLeast(1)
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        val therm = if (Build.VERSION.SDK_INT >= 29) pm.currentThermalStatus else 0
        val mustPause = (s.onlyCharging && !charging) || (!charging && level < 15) || therm >= 3
        val slow = pm.isPowerSaveMode || therm == 2
        val st = core.engine.status().state
        if (mustPause && st == "running") {
            autoPaused = true
            core.pause()
        } else if (!mustPause && autoPaused && st == "paused") {
            autoPaused = false
            core.resume()
        }
        if (slow != throttled) {
            throttled = slow
            core.setThreads(if (slow) 1 else (s.threads.takeIf { it > 0 } ?: Runtime.getRuntime().availableProcessors()))
        }
    }

    override fun onTimeout(startId: Int, fgsType: Int) {
        App.core(this).pause()
        WorkManager.getInstance(this).enqueueUniqueWork(
            ResumeWorker.NAME,
            ExistingWorkPolicy.REPLACE,
            OneTimeWorkRequestBuilder<ResumeWorker>().setInitialDelay(2, TimeUnit.HOURS).build(),
        )
        finish()
    }

    private fun finish(final: uniffi.kfil_ffi.FfiStatus? = null) {
        runCatching { unregisterReceiver(battery) }
        if (Build.VERSION.SDK_INT >= 29) (thermal as? PowerManager.OnThermalStatusChangedListener)?.let {
            (getSystemService(Context.POWER_SERVICE) as PowerManager).removeThermalStatusListener(it)
        }
        thermal = null
        wake?.let { if (it.isHeld) it.release() }
        wake = null
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as android.app.NotificationManager
        nm.cancel(NOTIFY_ID)
        if (final != null && (final.state == "done" || final.state == "error")) {
            val open = PendingIntent.getActivity(this, 5, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
            val text = if (final.state == "done") "${final.groups} ${L.groups} · ${L.reclaim} ${Fmt.bytes(final.reclaim)}" else (final.error ?: "")
            nm.notify(
                NOTIFY_ID + 2,
                NotificationCompat.Builder(this, App.CHANNEL)
                    .setSmallIcon(R.drawable.ic_notify)
                    .setContentTitle(L.appName + " · " + L.state(final.state))
                    .setContentText(text)
                    .setAutoCancel(true)
                    .setContentIntent(open)
                    .build(),
            )
        }
        stopSelf()
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        const val NOTIFY_ID = 7
        const val ACTION_PAUSE = "pause"
        const val ACTION_RESUME = "resume"
        const val ACTION_STOP = "stop"

        fun start(ctx: Context, action: String? = null) {
            val i = Intent(ctx, ScanService::class.java).setAction(action)
            if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i) else ctx.startService(i)
        }
    }
}
