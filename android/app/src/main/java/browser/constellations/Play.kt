package browser.constellations

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.MediaPlayer
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.view.Surface
import org.json.JSONObject

/** Something that plays: a file of ours, or what a page plays. Times are in milliseconds. */
abstract class Playing {
    open val title get() = ""
    open val from get() = ""
    open val hidden get() = false
    var at = 0L; protected set
    var length = 0L; protected set
    /** How much of it is there already. */
    var ahead = 0L; protected set
    var going = false; protected set
    var waits = false; protected set
    var ended = false; protected set
    var live = false; protected set
    var muted = false; protected set
    var speed = 1f; protected set
    var wide = 0; protected set
    var high = 0; protected set
    /** Why it can't be played. */
    var broken = ""; protected set
    open val cover: Bitmap? get() = null
    open val hasNext get() = false
    open val hasPrevious get() = false
    abstract fun play()
    abstract fun pause()
    /** Brings `at` up to now. */
    open fun look() {}
    abstract fun seek(to: Long)
    open fun pace(x: Float) {}
    open fun loud() {}
    open fun next() {}
    open fun previous() {}
    /** For good. */
    open fun close() {}
    fun turn() { if (going) pause() else play() }
    protected fun told() = Now.changed(this)
}

/** Files from Downloads, one after the other. */
class FilePlay(c: Context, private val list: List<Downloads.Job>, private var which: Int) : Playing() {
    private val app = c.applicationContext
    private val sound = app.getSystemService(AudioManager::class.java)
    private var player: MediaPlayer? = null
    private var ready = false
    private var wants = true
    private var surface: Surface? = null
    /** On its way to another place; until it is there the player still says the old one. */
    private var seeking = false
    val job get() = list[which]
    val names get() = list.map { it.name.substringBeforeLast('.') }
    val place get() = which
    /** 0: each once, 1: this one again and again, 2: all of them from the beginning. */
    var again = 0
    val isSound get() = Files.group(job.name, job.type) == "Music"
    override val title get() = job.name.substringBeforeLast('.')
    override val from get() = Address.site(job.page.ifEmpty { job.url })
    override val hidden get() = job.private || job.locked
    override var cover: Bitmap? = null; private set
    override val hasNext get() = which < list.size - 1
    override val hasPrevious get() = which > 0

    private val talk = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(if (isSound) AudioAttributes.CONTENT_TYPE_MUSIC else AudioAttributes.CONTENT_TYPE_MOVIE).build()
    private var broke = false // stopped by another app's sound, to go on after it
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(talk).setOnAudioFocusChangeListener { f ->
        when (f) {
            AudioManager.AUDIOFOCUS_LOSS -> { broke = false; pause() }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> if (going) { pause(); broke = true }
            AudioManager.AUDIOFOCUS_GAIN -> if (broke) { broke = false; play() }
        }
    }.build()
    /** Headphones pulled out: the room need not hear it. */
    private val unplugged = object : BroadcastReceiver() { override fun onReceive(c: Context, i: Intent) = pause() }

    init { app.registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)); begin() }

    private fun begin() {
        player?.release()
        ready = false; ended = false; going = false; seeking = false; broken = ""; at = 0; length = 0; wide = 0; high = 0; cover = null; waits = true
        val j = job
        val p = MediaPlayer().also { player = it }
        p.setAudioAttributes(talk)
        p.setWakeMode(app, android.os.PowerManager.PARTIAL_WAKE_LOCK)
        p.setSurface(surface)
        p.setOnPreparedListener { if (it === player) { ready = true; waits = false; length = it.duration.coerceAtLeast(0).toLong(); ahead = length; j.length = length; if (j.seen in 5000 until length - 5000) { it.seekTo(j.seen, MediaPlayer.SEEK_CLOSEST); at = j.seen }; if (wants) play() else told() } }
        p.setOnSeekCompleteListener { if (it === player) { seeking = false; told() } }
        p.setOnVideoSizeChangedListener { m, w, h -> if (m === player) { wide = w; high = h; told() } }
        p.setOnCompletionListener { if (it === player && ready) { at = length; j.seen = 0; going = false; ended = true; if (again == 1) play() else if (again == 2) go(if (hasNext) which + 1 else 0) else if (isSound && hasNext) next() else told() } }
        p.setOnErrorListener { m, what, extra -> if (m === player) { android.util.Log.i("Constellations", "player: $what $extra"); fail() }; true }
        if (j.file == null) fail() else try { p.setDataSource(app, j.file!!); p.prepareAsync() } catch (_: Exception) { fail() }
        if (isSound) Thumbs.cover(app, j) { b -> if (j === job && b != null) { cover = b; told() } }
        told()
    }
    private fun fail() { ready = false; waits = false; going = false; broken = "This file can’t be played here"; told() }

    /** A picture that stands still is drawn once more on a new surface: it would stay black. */
    fun show(s: Surface?) { surface = s; runCatching { player?.setSurface(s); if (s != null && ready && !going && !isSound) player?.seekTo(at, MediaPlayer.SEEK_CLOSEST) } }

    override fun play() {
        wants = true
        val p = player ?: return
        if (!ready || sound.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) { told(); return }
        if (ended) { ended = false; p.seekTo(0) }
        p.start()
        runCatching { p.playbackParams = p.playbackParams.setSpeed(speed) }
        going = true; told()
    }
    override fun pause() { wants = false; if (ready && going) { player?.pause(); going = false; keep() }; told() }
    override fun seek(to: Long) { if (!ready) return; at = to.coerceIn(0, length); ended = false; seeking = true; player?.seekTo(at, MediaPlayer.SEEK_CLOSEST); told() }
    override fun pace(x: Float) { speed = x; if (going) runCatching { player?.let { it.playbackParams = it.playbackParams.setSpeed(x) } }; told() }
    override fun next() = go(which + 1)
    override fun previous() { if (at > 4000 || !hasPrevious) seek(0) else go(which - 1) }
    fun go(to: Int) { if (to in list.indices) { keep(); which = to; wants = true; begin() } }
    override fun look() { if (ready && !ended && !seeking) at = runCatching { player!!.currentPosition.toLong() }.getOrDefault(at) }
    private fun keep() { look(); if (length > 0) { job.seen = if (at > length - 5000) 0 else at; MainActivity.downloads?.save() } }
    override fun close() { if (ready) keep(); player?.release(); player = null; ready = false; going = false; sound.abandonAudioFocusRequest(focus); runCatching { app.unregisterReceiver(unplugged) } }
}

/** What a page plays. `state` comes from `video.js` once our player is open on it; before that the engine tells the least. */
class PagePlay(val tab: Tab) : Playing() {
    companion object {
        /** YouTube's own words for them. */
        val SIZES = linkedMapOf("highres" to "4320p", "hd2880" to "2880p", "hd2160" to "2160p", "hd1440" to "1440p", "hd1080" to "1080p", "hd720" to "720p", "large" to "480p", "medium" to "360p", "small" to "240p", "tiny" to "144p")
        fun fitting(there: List<String>, wish: String): String = SIZES.keys.toList().let { all -> there.firstOrNull { all.indexOf(it) >= all.indexOf(wish) } ?: there.lastOrNull() ?: "" }
    }
    override val title get() = (tab.track.ifEmpty { tab.name })
    override val from get() = Address.site(tab.url)
    override val hidden get() = tab.private
    override val cover: Bitmap? get() = tab.cover
    /** Its subtitles (id, name), which of them is shown, and what they say now. */
    var subs = emptyList<Pair<String, String>>(); private set
    var chosen: String? = null
    var text = ""; private set
    /** Where its file is, when it has one. */
    var source = ""; private set
    /** Switched off once, they stay off for the next video. */
    fun subtitle(id: String) { Prefs.note("subs", if (id.isEmpty()) "off" else ""); chosen = id; if (id.isEmpty()) text = ""; say("subs", id); told() }
    fun words(o: JSONObject) {
        o.optJSONArray("subs")?.let { l -> subs = (0 until minOf(l.length(), 100)).mapNotNull { l.optJSONObject(it) }.map { it.optString("id") to it.optString("label").ifBlank { "Subtitles" } }; if (chosen == null) { if (Prefs.note("subs") == "off") subtitle("") else chosen = o.optString("chosen").ifEmpty { null } } }
        o.optJSONArray("sizes")?.let { l ->
            sizes = (0 until minOf(l.length(), 20)).map { l.optString(it) }.filter { it in SIZES }.sortedBy { SIZES.keys.indexOf(it) }
            size = o.optString("size")
            // The size chosen last counts for every video; one that doesn't have it gets its next smaller one.
            if (!asked && sizes.isNotEmpty()) { asked = true; if (kept.isNotEmpty()) say("size", fitting(sizes, kept)) }
        }
        if (o.has("text")) text = if (chosen == "") "" else o.optString("text").take(500)
        told()
    }
    /** The sizes it can be had in (YouTube), the largest first, and which it is now. */
    var sizes = emptyList<String>(); private set
    var size = ""; private set
    private var asked = false
    /** What was chosen; empty: the site decides by how fast the line is. */
    val kept get() = Prefs.note("size")
    fun size(q: String) { Prefs.note("size", q); say("size", if (q.isEmpty()) "" else fitting(sizes, q)); told() }

    /** Our player is open on it. */
    var taken = false
    private val offers get() = tab.offers
    override val hasNext get() = offers and org.mozilla.geckoview.MediaSession.Feature.NEXT_TRACK != 0L
    override val hasPrevious get() = offers and org.mozilla.geckoview.MediaSession.Feature.PREVIOUS_TRACK != 0L
    private fun say(what: String, value: Any = 0) = Engine.ask("player", "to" to what, "value" to value) { }

    fun state(o: JSONObject) {
        fun ms(n: String) = (o.optDouble(n, 0.0).takeIf { it.isFinite() && it >= 0 && it < 1e9 } ?: 0.0).times(1000).toLong()
        // After a jump the page may still tell where it was.
        val here = ms("at"); val time = android.os.SystemClock.elapsedRealtime()
        if (time > jumped || kotlin.math.abs(here - base) < 1500) { base = here; since = time; at = here; jumped = 0 }
        length = ms("length"); ahead = ms("ahead"); live = o.optBoolean("live"); going = o.optBoolean("going"); waits = o.optBoolean("waits"); ended = o.optBoolean("ended"); source = o.optString("file").takeIf(Address::isWeb) ?: ""; muted = o.optBoolean("muted")
        speed = o.optDouble("rate", 1.0).toFloat().coerceIn(.0625f, 16f); wide = o.optInt("width").coerceIn(0, 20000); high = o.optInt("height").coerceIn(0, 20000)
        if (wide > 0 && high > 0) tab.shape = android.util.Rational(wide, high)
        told()
    }
    fun state(on: Boolean) { going = on; told() }
    /** The page says where it is about once a second; between that it is counted on. */
    private var base = 0L
    private var since = 0L
    private var jumped = 0L
    override fun look() { if (taken && going && !waits && jumped == 0L) at = (base + ((android.os.SystemClock.elapsedRealtime() - since) * speed).toLong()).let { if (length > 0) it.coerceAtMost(length) else it } }
    fun place(length: Double, at: Double) { if (!taken) { if (length.isFinite()) this.length = (length * 1000).toLong(); this.at = (at * 1000).toLong(); told() } }
    override fun play() { if (taken) say("play") else tab.media?.play() }
    override fun pause() { if (taken) say("pause") else tab.media?.pause() }
    override fun seek(to: Long) { at = to; base = to; since = android.os.SystemClock.elapsedRealtime(); jumped = since + 2500; ended = false; if (taken) say("to", to / 1000.0) else tab.media?.seekTo(to / 1000.0, false); told() }
    override fun pace(x: Float) { speed = x; say("rate", x.toDouble()); told() }
    override fun loud() { say("sound") }
    override fun next() { tab.media?.nextTrack() }
    override fun previous() { tab.media?.previousTrack() }
}

/** The one thing that plays, for our player, Android's lock screen and headphone buttons. */
@SuppressLint("StaticFieldLeak") // the application's context
object Now {
    var playing: Playing? = null; private set
    /** The open player, told on the main thread. */
    var watcher: () -> Unit = {}
    /** The app's window, for its pill. */
    var told: () -> Unit = {}
    private var app: Context? = null
    private var session: MediaSession? = null
    val token get() = session?.sessionToken

    /** When it stops by itself, by the phone's running clock; 0 for never. It goes on counting when the next one plays. */
    var until = 0L; private set
    private val clock = android.os.Handler(android.os.Looper.getMainLooper())
    private val stop = Runnable { until = 0; playing?.let { it.pause(); changed(it) } }
    fun stopIn(minutes: Int) {
        clock.removeCallbacks(stop)
        until = if (minutes > 0) android.os.SystemClock.uptimeMillis() + minutes * 60_000L else 0
        if (until > 0) clock.postAtTime(stop, until)
        watcher()
    }

    fun begin(c: Context, p: Playing) {
        if (playing === p) return
        playing?.close()
        app = c.applicationContext
        playing = p
        if (session == null) session = MediaSession(app!!, "Constellations").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() { playing?.play() }
                override fun onPause() { playing?.pause() }
                override fun onStop() { playing?.pause() }
                override fun onSeekTo(pos: Long) { playing?.seek(pos) }
                override fun onSkipToNext() { playing?.next() }
                override fun onSkipToPrevious() { playing?.previous() }
                override fun onFastForward() { playing?.let { it.seek(it.at + 10_000) } }
                override fun onRewind() { playing?.let { it.seek((it.at - 10_000).coerceAtLeast(0)) } }
            })
            setSessionActivity(PendingIntent.getActivity(app, 2, Intent(app, MainActivity::class.java).setAction(Sound.PLAYER), PendingIntent.FLAG_IMMUTABLE))
        }
        session!!.isActive = true
        said = emptyList(); was = emptyList()
        changed(p)
    }

    fun end(p: Playing? = playing) {
        if (p == null || playing !== p) return
        playing = null
        stopIn(0)
        p.close()
        session?.release(); session = null
        app?.let { it.stopService(Intent(it, Sound::class.java)) }
        told()
    }

    private var said: List<Any?> = emptyList()
    private var was: List<Any?> = emptyList()
    private var toldAt = 0L
    private var toldWhen = 0L
    fun changed(p: Playing) {
        if (p !== playing) return
        val s = session ?: return
        p.look()
        // Android counts on by itself, too: it is only told what it can't know.
        val state = listOf(p.going, p.waits, p.broken, p.speed, p.length > 0, p.hasNext, p.hasPrevious)
        val time = android.os.SystemClock.elapsedRealtime()
        val guess = toldAt + if (p.going && !p.waits) ((time - toldWhen) * p.speed).toLong() else 0
        if (state != was || kotlin.math.abs(p.at - guess) > 1000) { was = state; toldAt = p.at; toldWhen = time; s.setPlaybackState(PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_STOP or (if (p.length > 0) PlaybackState.ACTION_SEEK_TO else 0) or (if (p.hasNext) PlaybackState.ACTION_SKIP_TO_NEXT else 0) or (if (p.hasPrevious) PlaybackState.ACTION_SKIP_TO_PREVIOUS else 0))
            .setState(if (p.broken.isNotEmpty()) PlaybackState.STATE_ERROR else if (p.waits) PlaybackState.STATE_BUFFERING else if (p.going) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED, p.at, if (p.going) p.speed else 0f).build()) }
        // What is private is nobody's business on the lock screen.
        val about = listOf(p, p.title, p.from, p.length, p.cover)
        if (about != said) {
            said = about
            s.setMetadata(MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, if (p.hidden) "Private" else p.title).putString(MediaMetadata.METADATA_KEY_ARTIST, if (p.hidden) "" else p.from)
                .apply { if (p.length > 0) putLong(MediaMetadata.METADATA_KEY_DURATION, p.length); if (!p.hidden) p.cover?.let { putBitmap(MediaMetadata.METADATA_KEY_ART, it) } }.build())
        }
        Sound.look()
        watcher(); told()
    }
}

/** Runs while something plays that the owner may leave the app with, so that Android lets it go on. */
class Sound : Service() {
    override fun onBind(i: Intent?) = null
    override fun onCreate() { super.onCreate(); here = this }
    override fun onDestroy() { here = null; Widget.plays(this, null); super.onDestroy() }
    override fun onStartCommand(i: Intent?, flags: Int, id: Int): Int {
        when (i?.action) { "turn" -> Now.playing?.turn(); "next" -> Now.playing?.next(); "previous" -> Now.playing?.previous() }
        // Android wants the sign at once, whatever the state is by now.
        startForeground(2, sign(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        shown = null
        update()
        return START_NOT_STICKY
    }
    /** The app was swiped away: what a page plays ends with it. */
    override fun onTaskRemoved(i: Intent?) { Now.end(); stopSelf() }

    private var shown: List<Any?>? = null
    private fun update() {
        val p = Now.playing ?: run { stopForeground(STOP_FOREGROUND_REMOVE); stopSelf(); return }
        val now = listOf(p, p.title, p.going, p.hasNext, p.hasPrevious, p.cover)
        if (now == shown) return
        shown = now
        Widget.plays(this, p)
        if (p.going || p.waits) startForeground(2, sign(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        else { getSystemService(NotificationManager::class.java).notify(2, sign()); stopForeground(STOP_FOREGROUND_DETACH) } // it may be wiped away now
    }

    private fun sign(): Notification {
        val p = Now.playing
        getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel("playing", "Playing", NotificationManager.IMPORTANCE_LOW))
        val b = Notification.Builder(this, "playing").setSmallIcon(R.drawable.sign).setContentTitle(if (p == null || p.hidden) "Private" else p.title).setContentText(if (p == null || p.hidden) "" else p.from)
            .setContentIntent(PendingIntent.getActivity(this, 2, Intent(this, MainActivity::class.java).setAction(PLAYER), PendingIntent.FLAG_IMMUTABLE)).setOngoing(p?.going == true).setOnlyAlertOnce(true).setShowWhen(false)
        if (p?.hidden == false) p.cover?.let { b.setLargeIcon(it) }
        var n = 0
        fun add(what: String, name: String, sign: Int) { b.addAction(Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this, sign), name, PendingIntent.getService(this, 10 + n, Intent(this, Sound::class.java).setAction(what), PendingIntent.FLAG_IMMUTABLE)).build()); n++ }
        if (p?.hasPrevious == true) add("previous", "Previous", R.drawable.previous)
        val main = n
        add("turn", if (p?.going == true) "Pause" else "Play", if (p?.going == true) R.drawable.pause else R.drawable.play)
        if (p?.hasNext == true) add("next", "Next", R.drawable.next)
        return b.setStyle(Notification.MediaStyle().setMediaSession(Now.token).setShowActionsInCompactView(main)).build()
    }

    companion object {
        const val PLAYER = "browser.constellations.PLAYER"
        @SuppressLint("StaticFieldLeak") // only while it lives
        private var here: Sound? = null
        fun look() { here?.update() }
        /** Called when the app is being left, or a sound of our own begins. */
        fun begin(c: Context) { if (here == null && Now.playing?.going == true) runCatching { c.startForegroundService(Intent(c, Sound::class.java)) } }
    }
}
