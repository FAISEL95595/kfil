package org.kfil.android

import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.work.CoroutineWorker
import androidx.work.ForegroundInfo
import androidx.work.WorkerParameters
import kotlinx.coroutines.delay
import org.kfil.shared.L

class ResumeWorker(ctx: Context, params: WorkerParameters) : CoroutineWorker(ctx, params) {
    override suspend fun doWork(): Result {
        val core = App.core(applicationContext)
        val n = NotificationCompat.Builder(applicationContext, App.CHANNEL)
            .setSmallIcon(R.drawable.ic_notify)
            .setContentTitle(L.appName)
            .setContentText(L.state("running"))
            .setOngoing(true)
            .build()
        val info = if (Build.VERSION.SDK_INT >= 29) ForegroundInfo(ScanService.NOTIFY_ID + 1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else ForegroundInfo(ScanService.NOTIFY_ID + 1, n)
        runCatching { setForeground(info) }.onFailure { return Result.retry() }
        if (!core.running()) runCatching { core.start() }.onFailure { return Result.failure() } else core.resume()
        try {
            while (true) {
                val st = core.engine.status().state
                if (st != "running" && st != "paused") break
                delay(2000)
            }
        } finally {
            if (isStopped) core.pause()
        }
        core.refresh()
        return Result.success()
    }

    companion object {
        const val NAME = "kfil-resume"
    }
}
