package browser.constellations

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.graphics.Canvas
import android.graphics.Paint
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONArray
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantLock

/**
 * New versions of the app, from its releases on GitHub. They are fetched on Wi-Fi and installed while the phone lies unused.
 * Android allows an app to renew itself without asking each time once the owner has let it install apps, and it takes only
 * a file signed with the same key. The file is looked at here too, before Android is bothered with it.
 */
@SuppressLint("StaticFieldLeak") // only while it is in front
object Updates {
    private const val DAY = 86_400_000L
    private const val JOB = 7
    class Release(val version: String, val file: String, val size: Long, val sha256: String)

    /** The copy for tests has another name, so a released file is no newer version of it. */
    private val able = BuildConfig.APPLICATION_ID == "browser.constellations.android"
    private val one = ReentrantLock()
    /** How much of it is here, whoever began it. */
    @Volatile private var got = 0L
    var front: MainActivity? = null

    private fun folder(c: Context) = File(c.cacheDir, "update")
    private fun file(c: Context, version: String) = File(folder(c), "${version.filter { it.isLetterOrDigit() || it in ".-" }}.apk")
    fun allowed(c: Context) = c.packageManager.canRequestPackageInstalls()
    fun askAndroid(ui: MainActivity) = ui.start(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${ui.packageName}")))

    /** At every start of the app: what an update left behind, and the daily look while nobody uses the phone. */
    fun begin(ui: MainActivity) {
        ui.getSystemService(NotificationManager::class.java).cancel(READY)
        val was = Prefs.note("version")
        if (was != BuildConfig.VERSION_NAME) {
            Prefs.note("version", BuildConfig.VERSION_NAME)
            if (was.isNotEmpty()) { ui.say("Updated to version ${BuildConfig.VERSION_NAME}"); Net.aside({ folder(ui.applicationContext).deleteRecursively() }) {} }
        }
        plan(ui)
    }
    fun plan(c: Context) {
        val jobs = c.getSystemService(JobScheduler::class.java)
        if (!able || !Prefs.updateCheck || !Prefs.updateSelf) { jobs.cancel(JOB); return }
        // Asking anew would begin the day anew.
        if (jobs.getPendingJob(JOB) == null) jobs.schedule(JobInfo.Builder(JOB, ComponentName(c, Renew::class.java)).setPeriodic(DAY).setRequiresDeviceIdle(true).setRequiredNetworkType(JobInfo.NETWORK_TYPE_UNMETERED).build())
    }

    private fun ask() = newest(Net.text(BuildConfig.RELEASES, mapOf("Accept" to "application/vnd.github+json")))?.takeIf { newer(it.version, BuildConfig.VERSION_NAME) }

    /** `asked`: the owner wants to know, so also say when there is none. */
    fun look(ui: MainActivity, asked: Boolean) {
        if (!asked && (!Prefs.updateCheck || System.currentTimeMillis() - (Prefs.note("looked").toLongOrNull() ?: 0) < DAY)) return
        if (asked) ui.say("Looking")
        val app = ui.applicationContext
        Net.aside(::ask) { r ->
            if (r.isFailure) { if (asked) ui.say("GitHub can’t be reached now"); return@aside }
            Prefs.note("looked", "${System.currentTimeMillis()}")
            val new = r.getOrNull()
            if (new == null) { if (asked) ui.say("This is the newest version"); return@aside }
            if (!asked && Prefs.note("refused") == new.version) return@aside
            // The first time it is only fetched. When it is still here a day later, the phone was never left alone for long enough.
            if (!asked && able && Prefs.updateSelf && allowed(app) && !file(app, new.version).isFile) { if (free(app)) Net.aside({ fetch(app, new) }) {}; return@aside }
            offer(ui, new)
        }
    }

    private fun offer(ui: MainActivity, new: Release) {
        if (ui.isDestroyed) return
        val no = "Not now" to { Prefs.note("refused", new.version) }
        val title = "Version ${new.version} is there"
        if (!able) ui.cards.question(title, "This is the copy for tests. The app itself is downloaded from GitHub and stands beside it.", buttons = listOf(no, "Download" to { ui.fetchFile(new.file, "", false) }))
        else if (!allowed(ui)) ui.cards.question(title, "Android wants to know once whether Constellations may install its new versions. Switch it on there, come back and look again. Your tabs and settings stay.", buttons = listOf(no, "Go there" to { Prefs.note("looked", ""); askAndroid(ui) }))
        else ui.cards.question(title, "The app closes while it is installed. Your tabs and settings stay, private tabs are closed.", buttons = listOf(no, "Install" to {
            val app = ui.applicationContext
            got = 0
            showing(ui, new)
            Net.aside({ val f = fetch(app, new); step = "Installing"; Prefs.note("asked", new.version); install(app, f) }) { r -> r.exceptionOrNull()?.let { failed(if (it is Wrong) "The file is not right, so it was not installed" else "Version ${new.version} could not be fetched") } }
        }))
    }

    @Volatile private var step = ""
    private var shown: View? = null
    /** The card that says how far it is, until Android closes the app (Android 17 opens it again if it was in front). Put away, it goes on all the same. */
    private fun showing(ui: MainActivity, new: Release) {
        step = "Fetching"
        val col = ui.cards.column().apply { setPadding(ui.dp(18), ui.dp(18), ui.dp(18), ui.dp(18)) }
        val name = ui.text("Fetching version ${new.version}", 16f, Look.TEXT, 500)
        val note = ui.text("", 14f, Look.SOFT, oneLine = false)
        val bar = Bar(ui)
        col.addView(name)
        col.addView(note, LinearLayout.LayoutParams(-1, -2).apply { topMargin = ui.dp(6) })
        col.addView(bar, LinearLayout.LayoutParams(-1, ui.dp(4)).apply { topMargin = ui.dp(14) })
        shown = col
        ui.cards.open(col) { shown = null }
        val mb = { n: Long -> "${(n + 500_000) / 1_000_000}" }
        col.post(object : Runnable { override fun run() {
            if (shown !== col || ui.isDestroyed) return
            val inside = step != "Fetching"
            val here = got.coerceAtMost(new.size)
            // Only what is new is written: a screen reader hears every change.
            fun TextView.now(words: String) { if (text.toString() != words) text = words }
            name.now(if (inside) "Installing version ${new.version}" else "Fetching version ${new.version}")
            note.now(if (!inside) "${mb(here)} of ${mb(new.size)} MB" else if (tells(ui)) "The app closes for a moment. If it does not come back by itself, a notification says when it is ready." else "The app closes for a moment. If it does not come back by itself, open it again after about ten seconds.")
            bar.part = if (inside) 1f else if (new.size > 0) here.toFloat() / new.size else 0f
            col.postDelayed(this, 200)
        } })
    }
    private class Bar(c: Context) : View(c) {
        var part = 0f; set(v) { if (v != field) { field = v; contentDescription = "${(v * 100).toInt()} percent"; invalidate() } }
        private val p = Paint(Paint.ANTI_ALIAS_FLAG)
        override fun onDraw(c: Canvas) {
            val w = width.toFloat(); val h = height.toFloat()
            p.color = Look.HAIR; c.drawRoundRect(0f, 0f, w, h, h / 2, h / 2, p)
            if (part > 0) { p.color = Look.ACCENT; c.drawRoundRect(0f, 0f, (w * part).coerceAtLeast(h), h, h / 2, h / 2, p) }
        }
    }
    private fun failed(words: String) {
        Prefs.note("asked", "")
        if (shown != null) { shown = null; front?.cards?.close(true) }
        front?.say(words)
    }

    // --- The app is closed while it is replaced, so the new version says itself that it is there ---

    private fun tells(c: Context) = c.getSystemService(NotificationManager::class.java).areNotificationsEnabled()
    class Ready : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) {
            if (i.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
            Prefs.open(c)
            // One that was installed by itself in the night is told in the app.
            if (Prefs.note("asked").isEmpty()) return
            Prefs.note("asked", "")
            val m = c.getSystemService(NotificationManager::class.java)
            m.createNotificationChannel(NotificationChannel("updates", "New versions", NotificationManager.IMPORTANCE_HIGH).apply { setSound(null, null) })
            val open = PendingIntent.getActivity(c, 2, Intent(c, MainActivity::class.java).setAction(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), PendingIntent.FLAG_IMMUTABLE)
            m.notify(READY, Notification.Builder(c, "updates").setSmallIcon(R.drawable.sign).setContentTitle("Version ${BuildConfig.VERSION_NAME} is installed").setContentText("Tap to open Constellations").setContentIntent(open).setAutoCancel(true).build())
        }
    }
    private const val READY = 9

    class Wrong(why: String) : IOException(why)

    /** Fetches a version, unless it is here already, and makes sure of it. */
    fun fetch(c: Context, new: Release, go: () -> Boolean = { true }): File {
        // It may be on its way already, begun by itself after the start: whoever asks waits for that one.
        while (!one.tryLock(500, TimeUnit.MILLISECONDS)) if (!go()) throw IOException("stopped")
        try {
            val f = file(c, new.version)
            if (!f.isFile) {
                folder(c).deleteRecursively(); folder(c).mkdirs()
                val part = File(folder(c), "part")
                got = 0
                Net.file(new.file, part, minOf(new.size, 400_000_000), { trusted(it) }, go) { got = it }
                if (!part.renameTo(f)) throw IOException("no room")
            }
            try { check(c, f, new) } catch (e: Exception) { f.delete(); throw e }
            return f
        } finally { one.unlock() }
    }
    /** Only this project's own files, and GitHub's servers they are kept on. */
    fun trusted(url: String, trial: Boolean = BuildConfig.DEBUG) = trial || url.startsWith("https://github.com/13LA7E/Odys-Brows/releases/download/android-v") || url.startsWith("https://") && Address.host(url).endsWith(".githubusercontent.com")

    private fun check(c: Context, f: File, new: Release) {
        if (f.length() != new.size) throw Wrong("size")
        if (new.sha256.isNotEmpty()) {
            val d = MessageDigest.getInstance("SHA-256"); val b = ByteArray(1 shl 16)
            f.inputStream().use { i -> while (true) { val n = i.read(b); if (n < 0) break; d.update(b, 0, n) } }
            if (d.digest().joinToString("") { "%02x".format(it) } != new.sha256) throw Wrong("sum")
        }
        val p = c.packageManager
        val its = p.getPackageArchiveInfo(f.path, PackageManager.GET_SIGNING_CERTIFICATES) ?: throw Wrong("no app")
        val own = p.getPackageInfo(c.packageName, PackageManager.GET_SIGNING_CERTIFICATES)
        if (its.packageName != c.packageName || its.longVersionCode <= own.longVersionCode) throw Wrong("not newer")
        if (keys(its).isEmpty() || keys(its) != keys(own)) throw Wrong("another key")
    }
    private fun keys(p: PackageInfo) = p.signingInfo?.apkContentsSigners.orEmpty().map { it.toCharsString() }.toSet()

    /** The installation Android is asked for now. What it says to an older one, given up for this, is nobody's business. */
    @Volatile private var session = -1
    fun install(c: Context, f: File) {
        val i = c.packageManager.packageInstaller
        i.mySessions.forEach { runCatching { i.abandonSession(it.sessionId) } }
        val p = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply { setAppPackageName(c.packageName); setSize(f.length()); if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED) }
        val id = i.createSession(p)
        session = id
        try {
            i.openSession(id).use { s ->
                s.openWrite("app", 0, f.length()).use { out -> f.inputStream().use { it.copyTo(out, 1 shl 16) }; s.fsync(out) }
                // Android writes into this message how it went.
                s.commit(PendingIntent.getBroadcast(c, 0, Intent(c, Answer::class.java), PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0).intentSender)
            }
        } catch (e: Exception) { runCatching { i.abandonSession(id) }; throw e }
    }

    /** While the phone lies there: looks, fetches, and installs if that takes nothing from the owner. */
    fun aside(c: Context, go: () -> Boolean) {
        if (!allowed(c)) return
        val new = ask() ?: return
        if (Prefs.note("refused") == new.version) return
        val f = fetch(c, new, go)
        if (go() && quiet()) install(c, f)
    }
    private fun quiet() = front == null && Now.playing == null && MainActivity.downloads?.jobs?.none { it.running } != false && (!Engine.started || Engine.tabs.open.toList().none { it.private || it.playing })

    private fun free(c: Context) = c.getSystemService(ConnectivityManager::class.java).let { it.getNetworkCapabilities(it.activeNetwork) }?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) == true

    /** The highest version among the releases for Android, and its file. */
    fun newest(json: String): Release? {
        val l = JSONArray(json)
        return (0 until l.length()).map { l.getJSONObject(it) }.filter { !it.optBoolean("draft") && it.optString("tag_name").startsWith("android-v") }.mapNotNull { o ->
            val files = o.optJSONArray("assets") ?: return@mapNotNull null
            (0 until files.length()).map { files.getJSONObject(it) }.find { it.optString("browser_download_url").endsWith(".apk") }?.let {
                Release(o.optString("tag_name").removePrefix("android-v"), it.optString("browser_download_url"), it.optLong("size"), it.optString("digest").takeIf { d -> d.startsWith("sha256:") }?.removePrefix("sha256:")?.lowercase() ?: "")
            }
        }.maxWithOrNull { a, b -> if (newer(a.version, b.version)) 1 else if (newer(b.version, a.version)) -1 else 0 }
    }
    fun newer(a: String, b: String): Boolean {
        val x = a.split('.', '-').map { it.toIntOrNull() ?: 0 }; val y = b.split('.', '-').map { it.toIntOrNull() ?: 0 }
        for (i in 0 until maxOf(x.size, y.size)) { val d = x.getOrElse(i) { 0 } - y.getOrElse(i) { 0 }; if (d != 0) return d > 0 }
        return false
    }

    /** What Android says to an installation. When it went well the app is not there to hear it. */
    class Answer : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) {
            if (session != -1 && i.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, session) != session) return
            when (i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
                PackageInstaller.STATUS_SUCCESS -> Unit
                // It wants to ask after all. Nobody is asked while the app is not in front; the next look offers it again.
                PackageInstaller.STATUS_PENDING_USER_ACTION -> (if (Build.VERSION.SDK_INT >= 33) i.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java) else @Suppress("DEPRECATION") i.getParcelableExtra(Intent.EXTRA_INTENT))?.let { q -> front?.start(q) }
                PackageInstaller.STATUS_FAILURE_ABORTED -> failed("Not installed")
                PackageInstaller.STATUS_FAILURE_STORAGE -> failed("There is too little room for the new version")
                else -> failed("Android did not install the new version")
            }
        }
    }

    class Renew : JobService() {
        @Volatile private var stopped = false
        override fun onStartJob(p: JobParameters): Boolean {
            Prefs.open(applicationContext)
            Net.aside({ aside(applicationContext) { !stopped } }) { if (!stopped) jobFinished(p, false) }
            return true
        }
        override fun onStopJob(p: JobParameters): Boolean { stopped = true; return false }
    }
}
