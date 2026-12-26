package browser.constellations

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon as Sign
import android.os.Handler
import android.os.Looper

/** Runs only while files are coming in, so that Android lets them finish when the app is left. Shows how far they are. */
class Keep : Service() {
    private val main = Handler(Looper.getMainLooper())
    private val tick = object : Runnable { override fun run() { if (show()) main.postDelayed(this, 1000) else { stopForeground(STOP_FOREGROUND_REMOVE); stopSelf() } } }

    override fun onBind(i: Intent?) = null
    override fun onStartCommand(i: Intent?, flags: Int, id: Int): Int {
        if (i?.action == "stop") MainActivity.downloads?.let { d -> d.jobs.filter { it.running }.forEach(d::pause) }
        main.removeCallbacks(tick)
        // Android wants the sign at once, whatever the state is by now.
        startForeground(1, sign(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        tick.run()
        return START_NOT_STICKY
    }
    /** Android gives this at most six hours a day. */
    override fun onTimeout(id: Int, type: Int) { MainActivity.downloads?.let { d -> d.jobs.filter { it.running }.forEach(d::pause) }; stopSelf() }
    override fun onDestroy() { main.removeCallbacks(tick); super.onDestroy() }

    private fun show(): Boolean {
        if (MainActivity.downloads?.jobs?.none { it.state == Downloads.State.RUNNING } != false) return false
        getSystemService(NotificationManager::class.java).notify(1, sign())
        return true
    }

    private fun sign(): Notification {
        val m = getSystemService(NotificationManager::class.java)
        m.createNotificationChannel(NotificationChannel("downloads", "Downloads", NotificationManager.IMPORTANCE_LOW))
        val now = MainActivity.downloads?.jobs.orEmpty().filter { it.state == Downloads.State.RUNNING }
        val size = now.sumOf { it.size.coerceAtLeast(0) }
        val known = now.isNotEmpty() && now.all { it.size > 0 }
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java).setAction(DOWNLOADS), PendingIntent.FLAG_IMMUTABLE)
        val stop = PendingIntent.getService(this, 1, Intent(this, Keep::class.java).setAction("stop"), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, "downloads").setSmallIcon(R.drawable.sign)
            // A private download's name is nobody's business on the lock screen.
            .setContentTitle(now.singleOrNull()?.let { if (it.private || it.locked) "A private download" else it.name } ?: "${now.size} downloads")
            .setContentText(now.sumOf { it.speed }.takeIf { it > 0 }?.let { "${android.text.format.Formatter.formatShortFileSize(this, it)} a second" } ?: "")
            .setProgress(100, if (known) (now.sumOf { it.done } * 100 / size).toInt() else 0, !known)
            .setOngoing(true).setOnlyAlertOnce(true).setContentIntent(open)
            .addAction(Notification.Action.Builder(null as Sign?, "Pause", stop).build()).build()
    }

    companion object {
        const val DOWNLOADS = "browser.constellations.DOWNLOADS"
        private var asked = 0L
        fun look(c: Context) {
            if (MainActivity.downloads?.jobs?.any { it.state == Downloads.State.RUNNING } != true) return
            val now = System.currentTimeMillis()
            if (now - asked < 1000) return
            asked = now
            // Not allowed when the app is not in front; the download goes on then for as long as Android lets it.
            runCatching { c.startForegroundService(Intent(c, Keep::class.java)) }
        }
    }
}
