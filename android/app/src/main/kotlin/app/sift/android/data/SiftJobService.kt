package app.sift.android.data

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.IBinder
import android.os.PowerManager
import kotlinx.coroutines.flow.MutableStateFlow
import app.sift.android.MainActivity

sealed interface ApplyUiState {
    data object Idle : ApplyUiState
    data class Running(val progress: JobProgress = JobProgress()) : ApplyUiState
    data class Done(val result: ApplyResult) : ApplyUiState
    data class Failed(val message: String) : ApplyUiState
}

object SiftJobBus {
    val state = MutableStateFlow<ApplyUiState>(ApplyUiState.Idle)
    @Volatile
    var repository: NativeSiftRepository? = null
}

object ActiveSift {
    @Volatile
    var repository: NativeSiftRepository? = null
}

class SiftJobService : Service() {
    private var wakeLock: PowerManager.WakeLock? = null
    private val channelId = "sift_jobs"
    private var notificationId = 4201

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(channelId, "Sorting jobs", NotificationManager.IMPORTANCE_LOW),
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                SiftJobBus.repository?.cancelJob()
                updateNotification("Stopping after this file", 0, 0)
                return START_NOT_STICKY
            }
            ACTION_APPLY -> {
                val planId = intent.getStringExtra(EXTRA_PLAN_ID) ?: run {
                    stopSelf()
                    return START_NOT_STICKY
                }
                startForeground(notificationId, notification("Moving files", 0, 0))
                val repo = SiftJobBus.repository
                if (repo == null) {
                    SiftJobBus.state.value = ApplyUiState.Failed("No library is open.")
                    stopSelf()
                    return START_NOT_STICKY
                }
                val manager = getSystemService(PowerManager::class.java)
                wakeLock = manager.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "sift:apply").apply {
                    setReferenceCounted(false)
                    acquire(30 * 60 * 1000L)
                }
                Thread {
                    try {
                        val result = repo.applyPlan(planId) { progress ->
                            SiftJobBus.state.value = ApplyUiState.Running(progress)
                            updateNotification("Moving files", progress.done, progress.total)
                        }
                        SiftJobBus.state.value = ApplyUiState.Done(result)
                    } catch (error: BridgeException) {
                        SiftJobBus.state.value = ApplyUiState.Failed(error.friendlyMessage())
                    } catch (error: Throwable) {
                        SiftJobBus.state.value = ApplyUiState.Failed(error.friendlyMessage())
                    } finally {
                        runCatching { wakeLock?.release() }
                        wakeLock = null
                        stopForeground(STOP_FOREGROUND_REMOVE)
                        stopSelf()
                    }
                }.start()
            }
            else -> stopSelf()
        }
        return START_NOT_STICKY
    }

    private fun updateNotification(text: String, done: Long, total: Long) {
        getSystemService(NotificationManager::class.java).notify(notificationId, notification(text, done, total))
    }

    private fun notification(text: String, done: Long, total: Long): Notification {
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val stop = PendingIntent.getService(
            this,
            1,
            Intent(this, SiftJobService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = Notification.Builder(this, channelId)
            .setSmallIcon(android.R.drawable.stat_sys_upload)
            .setContentTitle("sift")
            .setContentText(if (total > 0) "$text · $done of $total" else text)
            .setOngoing(true)
            .setContentIntent(open)
            .addAction(0, "Stop after this file", stop)
        if (total > 0) {
            builder.setProgress(total.toInt().coerceAtMost(100_000), done.toInt().coerceAtMost(100_000), false)
        } else {
            builder.setProgress(0, 0, true)
        }
        return builder.build()
    }

    companion object {
        const val ACTION_APPLY = "app.sift.android.action.APPLY"
        const val ACTION_STOP = "app.sift.android.action.STOP"
        const val EXTRA_PLAN_ID = "plan_id"

        fun startApply(context: Context, planId: String) {
            SiftJobBus.state.value = ApplyUiState.Running()
            val intent = Intent(context, SiftJobService::class.java)
                .setAction(ACTION_APPLY)
                .putExtra(EXTRA_PLAN_ID, planId)
            context.startForegroundService(intent)
        }
    }
}
