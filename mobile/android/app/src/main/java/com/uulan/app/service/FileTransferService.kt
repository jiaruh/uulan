package com.uulan.app.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import com.uulan.app.MainActivity
import com.uulan.app.R

class FileTransferService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val detail = intent?.getStringExtra(EXTRA_DETAIL).orEmpty()
        try {
            val n = buildNotification(this, detail)
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(NOTIFICATION_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
            } else {
                startForeground(NOTIFICATION_ID, n)
            }
            running = true
        } catch (_: Exception) {
            stopSelf()
            return START_NOT_STICKY
        }
        if (!wanted) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            running = false
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        running = false
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL_ID = "uulan_transfer"
        private const val NOTIFICATION_ID = 1002
        private const val EXTRA_DETAIL = "detail"

        @Volatile private var wanted = false
        @Volatile private var running = false

        fun update(context: Context, active: Boolean, detail: String = "") {
            if (!active) {
                if (!wanted) return
                wanted = false
                if (running) runCatching { context.stopService(Intent(context, FileTransferService::class.java)) }
                return
            }
            if (wanted && running) {
                runCatching {
                    context.getSystemService(NotificationManager::class.java)
                        ?.notify(NOTIFICATION_ID, buildNotification(context, detail))
                }
                return
            }
            wanted = true
            runCatching {
                context.startForegroundService(
                    Intent(context, FileTransferService::class.java).putExtra(EXTRA_DETAIL, detail),
                )
            }.onFailure { wanted = false }
        }

        private fun buildNotification(context: Context, detail: String): Notification {
            val nm = context.getSystemService(NotificationManager::class.java)
            nm?.createNotificationChannel(
                NotificationChannel(
                    CHANNEL_ID,
                    context.getString(R.string.transfer_channel),
                    NotificationManager.IMPORTANCE_LOW,
                ),
            )
            val openIntent = PendingIntent.getActivity(
                context,
                0,
                Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            return Notification.Builder(context, CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_transfer)
                .setContentTitle(context.getString(R.string.transfer_notification_title))
                .setContentText(detail.ifBlank { "正在传输文件…" })
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setContentIntent(openIntent)
                .build()
        }
    }
}
