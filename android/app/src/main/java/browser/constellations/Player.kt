package browser.constellations

import android.annotation.SuppressLint
import android.content.pm.ActivityInfo
import android.content.res.ColorStateList
import android.graphics.drawable.ClipDrawable
import android.graphics.drawable.Drawable
import android.graphics.drawable.InsetDrawable
import android.graphics.drawable.LayerDrawable
import android.media.AudioManager
import android.view.GestureDetector
import android.view.Gravity
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.SeekBar
import kotlin.math.abs

/** "4:07", "1:02:40". */
fun clock(ms: Long): String { val s = ms.coerceAtLeast(0) / 1000; return if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60) }

/** The player's ground: the bar's colour, nine tenths of it. */
private val GLASS get() = Look.SURFACE and 0xFFFFFF or (0xE6 shl 24)
private val AGAINS = listOf("Off", "This one", "All of them")

/** Texts that are set again and again: only a new one is work for the screen, and news for someone who hears it. */
private fun android.widget.TextView.put(words: CharSequence) { if (text.toString() != words.toString()) text = words }

/**
 * Our own player, over everything: for files from Downloads, and for the video of a page, which goes on being drawn by the
 * page below. Its buttons float over the picture as the bar does over a page, with a star on the line that shows how far it is.
 * Tap: buttons come and go. Twice at a side: ten seconds, and ten more with each further tap. Sideways: through the video. Up
 * and down: light (left) and sound (right). Held: twice as fast for as long. Two fingers: the picture fills the screen, or not.
 */
@SuppressLint("ViewConstructor")
class Player(private val ui: MainActivity) : FrameLayout(ui) {
    private var film: Playing? = null
    var isOpen = false; private set
    /** How many pages there were when one came to lie over the player; -1 while it is in front. */
    private var under = -1
    val inFront get() = isOpen && under < 0
    fun of(t: Tab) = page?.tab === t
    /** The video of a page that filled the screen by itself, so that it has to be told to stop that. */
    private var whole = false
    private val file get() = film as? FilePlay
    private val page get() = film as? PagePlay
    private val sound = ui.getSystemService(AudioManager::class.java)

    private val sky = Sky(ui, 60, 5)
    private val picture = SurfaceView(ui)
    private val cover = ImageView(ui).apply { scaleType = ImageView.ScaleType.CENTER_CROP; clipToOutline = true; background = round(Look.SURFACE, dp(20f)); importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }
    private val buttons = FrameLayout(ui)
    private val upper = LinearLayout(ui).apply { gravity = Gravity.CENTER_VERTICAL }
    private val middle = LinearLayout(ui).apply { gravity = Gravity.CENTER }
    /** Holds the panel with the line and the buttons. */
    private val lower = FrameLayout(ui)
    private val panel = LinearLayout(ui).apply { orientation = LinearLayout.VERTICAL; background = floating(dp(28f), GLASS); isClickable = true }
    private val name = ui.text("", 15f, Look.STRONG, 500)
    private val site = ui.text("", 12.5f, Look.SOFT)
    private val now = ui.text("0:00", 13f, Look.TEXT).apply { fontFeatureSettings = "tnum" }
    private val all = ui.text("", 13f, Look.SOFT).apply { fontFeatureSettings = "tnum"; gravity = Gravity.END or Gravity.CENTER_VERTICAL; background = ui.press(null, dp(8f)) }
    /** A tap on the length shows what is left instead. */
    private var countsDown = false
    private val bar = SeekBar(ui)
    private val turn: ImageView
    private val before: View
    private val after: View
    private val pace = ui.text("1×", 14f, Look.TEXT, 500).apply { gravity = Gravity.CENTER; background = ui.press(null, dp(24f)) }
    private val fine = ui.text("", 14f, Look.TEXT, 500).apply { gravity = Gravity.CENTER; background = ui.press(null, dp(24f)); setPadding(dp(12), 0, dp(12), 0); visibility = GONE }
    private val small: View
    private val ears: View
    private val unmute: View
    private val subs: View
    private val keep: View
    private val said = ui.text("", 17f, 0xFFFFFFFF.toInt(), 500, oneLine = false).apply { gravity = Gravity.CENTER; background = round(0xB3000000.toInt(), dp(8f)); setPadding(dp(12), dp(6), dp(12), dp(7)); visibility = GONE }
    private val rotate: View
    private val fill: ImageView
    private val latch: View
    private val sleep: ImageView
    private val tools = LinearLayout(ui).apply { background = floating(dp(24f), GLASS) }
    /** What the film looks like where the finger is on the line. */
    private val glimpse = ImageView(ui).apply { scaleType = ImageView.ScaleType.CENTER_CROP; background = round(Look.SURFACE, dp(12f)); clipToOutline = true; foreground = floating(dp(12f), 0); visibility = INVISIBLE; importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }
    private val scout = java.util.concurrent.Executors.newSingleThreadExecutor()
    private val scouted = java.util.concurrent.atomic.AtomicLong(-1)
    private val unlock: View
    private val hint = LinearLayout(ui).apply { gravity = Gravity.CENTER_VERTICAL; background = floating(dp(20f), GLASS); setPadding(dp(16), 0, dp(16), 0); alpha = 0f; visibility = INVISIBLE; tag = false; importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }
    private val hintSign = ImageView(ui)
    private val hintText = ui.text("", 14f, Look.TEXT, 500).apply { fontFeatureSettings = "tnum" }
    private val hintLevel = Line(ui)
    private val words = ui.text("", 14f, Look.SOFT, oneLine = false).apply { gravity = Gravity.CENTER }
    private var locked = false
    private var shown = false
    private var tiny = false
    private var dragging = false

    private fun sign(path: String, size: Int = 22, color: Int = Look.TEXT) = Icon(ui, path, size, color)
    private val playSign = Icon(ui, Look.PLAY, 34, Look.ON_ACCENT, filled = true)
    private val againSign = Icon(ui, Look.RELOAD, 30, Look.ON_ACCENT, 2f)
    private val pauseSign = Icon(ui, Look.PAUSE, 34, Look.ON_ACCENT, 2.6f)

    init {
        visibility = INVISIBLE; alpha = 0f; tag = false; isClickable = true
        accessibilityPaneTitle = "Player"
        val size = dp(48)
        addView(sky, LayoutParams(-1, -1))
        addView(picture, LayoutParams(-1, -1, Gravity.CENTER))
        addView(cover, LayoutParams(dp(240), dp(240), Gravity.CENTER).apply { bottomMargin = dp(90) })
        addView(words, LayoutParams(dp(280), -2, Gravity.CENTER).apply { topMargin = dp(80) })
        addView(said, LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL))
        addView(buttons, LayoutParams(-1, -1))
        buttons.addView(upper, LayoutParams(-1, -2))
        buttons.addView(middle, LayoutParams(-2, -2, Gravity.CENTER))
        buttons.addView(lower, LayoutParams(-1, -2, Gravity.BOTTOM))
        buttons.addView(glimpse, LayoutParams(dp(160), dp(90), Gravity.BOTTOM))
        lower.addView(panel, LayoutParams(-1, -2))

        upper.addView(glass(ui.button("Close the player", sign(Look.BACK, 20)) { close() }), size, size)
        val about = LinearLayout(ui).apply { orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER_VERTICAL; background = floating(dp(24f), GLASS); setPadding(dp(18), 0, dp(18), 0); addView(name); addView(site.apply { setPadding(0, dp(3), 0, 0) }) }
        // As wide as the name, but never over the buttons at its right.
        upper.addView(FrameLayout(ui).apply { addView(about, LayoutParams(-2, size)) }, LinearLayout.LayoutParams(0, size, 1f).apply { marginStart = dp(8); marginEnd = dp(8) })
        unmute = ui.button("Sound on", sign(Look.MUTE, 20, Look.WARN)) { film?.loud() }
        subs = ui.button("Subtitles", sign(Look.SUBS, 20)) { val p = page ?: return@button; ui.choose("Subtitles", listOf("" to "Off") + p.subs, p.chosen ?: if (p.text.isEmpty()) "" else p.subs.firstOrNull()?.first ?: "") { p.subtitle(it); stay() } }
        keep = ui.button("Download the video", sign(Look.SAVE, 20)) { page?.let { ui.films(it.tab) } }
        sleep = ui.button("Stop after a time", sign(Look.MOON, 20, Look.ACCENT)) { sleeping() }.apply { visibility = GONE }
        for (v in listOf(unmute, sleep, subs, keep)) tools.addView(v, size, size)
        upper.addView(tools, -2, size)

        fun step(name: String, path: String, icon: Int, act: () -> Unit) = glass(ui.button(name, sign(path, icon), act)).also { middle.addView(it, LinearLayout.LayoutParams(size, size).apply { marginStart = dp(6); marginEnd = dp(6) }) }
        before = step("Previous", Look.PREVIOUS, 20) { film?.previous(); stay() }
        step("Back 10 seconds", Look.BACK10, 24) { skip(-10) }
        turn = ImageView(ui).apply { scaleType = ImageView.ScaleType.CENTER; background = ui.press(round(Look.ACCENT, dp(36f)), dp(36f)); setOnClickListener { film?.turn(); stay() } }
        middle.addView(turn, LinearLayout.LayoutParams(dp(72), dp(72)).apply { marginStart = dp(8); marginEnd = dp(8) })
        step("On 10 seconds", Look.ON10, 24) { skip(10) }
        after = step("Next", Look.NEXT, 20) { film?.next(); stay() }

        val line = LinearLayout(ui).apply { gravity = Gravity.CENTER_VERTICAL; setPadding(dp(18), dp(4), dp(18), 0) }
        fun strip(c: Int) = InsetDrawable(round(c, dp(2f)), 0)
        // The star in a gap of the line, as the tabs stand on their trail.
        val knob = LayerDrawable(arrayOf(round(Look.SURFACE, dp(11f)).apply { setSize(dp(22), dp(22)) }, ui.star(20))).apply { setLayerSize(1, dp(20), dp(20)); setLayerGravity(1, Gravity.CENTER) }
        bar.apply {
            fun clip(c: Int, id: Int) = ClipDrawable(strip(c), Gravity.START, ClipDrawable.HORIZONTAL) to id
            val parts = listOf<Pair<Drawable, Int>>(strip(0x33FFFFFF) to android.R.id.background, clip(0x55FFFFFF, android.R.id.secondaryProgress), clip(Look.ACCENT, android.R.id.progress))
            progressDrawable = LayerDrawable(parts.map { it.first }.toTypedArray()).apply { parts.forEachIndexed { i, x -> setId(i, x.second); setLayerHeight(i, dp(3)); setLayerGravity(i, Gravity.CENTER_VERTICAL or Gravity.FILL_HORIZONTAL) } }
            thumb = knob; splitTrack = false; background = null
            thumbTintList = null; progressTintList = null
            max = 1000; contentDescription = "Where it is"
            setPadding(dp(12), 0, dp(12), 0)
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(s: SeekBar, p: Int, mine: Boolean) { if (mine) { val to = p * (film?.length ?: 0) / 1000; now.text = clock(to); if (dragging) glance(to, p / 1000f) else film?.seek(to) } }
                override fun onStartTrackingTouch(s: SeekBar) { dragging = true; removeCallbacks(hide) }
                override fun onStopTrackingTouch(s: SeekBar) { dragging = false; glance(-1); film?.let { x -> x.seek(s.progress * x.length / 1000) }; stay() }
            })
        }
        line.addView(now, LinearLayout.LayoutParams(-2, -2).apply { gravity = Gravity.CENTER_VERTICAL })
        line.addView(bar, LinearLayout.LayoutParams(0, size, 1f))
        all.setOnClickListener { countsDown = !countsDown; time(); stay() }
        line.addView(all, LinearLayout.LayoutParams(-2, size))
        panel.addView(line, LinearLayout.LayoutParams(-1, size))
        val row = LinearLayout(ui).apply { gravity = Gravity.CENTER_VERTICAL; setPadding(dp(6), 0, dp(6), dp(4)) }
        pace.setOnClickListener { speeds() }
        row.addView(pace, dp(60), size)
        fine.setOnClickListener { val p = page ?: return@setOnClickListener; ui.choose("Quality", listOf("" to "Automatic") + p.sizes.map { it to PagePlay.SIZES.getValue(it) }, p.kept.let { k -> if (k.isEmpty()) "" else PagePlay.fitting(p.sizes, k) }) { p.size(it); stay() } }
        row.addView(fine, LinearLayout.LayoutParams(-2, size))
        row.addView(View(ui), LinearLayout.LayoutParams(0, 1, 1f))
        latch = ui.button("Lock the buttons", sign(Look.LOCK, 20)) { lock(true) }
        ears = ui.button("Only the sound, in the background", sign(Look.EARS, 20)) { onlySound() }
        fill = ui.button("Fill the screen", sign(Look.WIDE, 20)) { fill(!filled); stay() }
        rotate = ui.button("Turn the picture", sign(Look.TURN, 20)) { ui.requestedOrientation = if (width > height) ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT else ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE; stay() }
        small = ui.button("Small window", sign(Look.WINDOW, 20)) { ui.float() }
        for (v in listOf(latch, ears, fill, rotate, small)) row.addView(v, size, size)
        row.addView(ui.button("More for the player", sign(Look.MORE, 20)) { more() }, size, size)
        panel.addView(row)

        unlock = ui.button("Unlock the buttons", sign(Look.LOCK, 22)) { lock(false) }.apply { background = ui.press(floating(dp(24f), GLASS), dp(24f)); visibility = INVISIBLE }
        addView(unlock, LayoutParams(size, size, Gravity.CENTER_HORIZONTAL or Gravity.BOTTOM).apply { bottomMargin = dp(40) })
        hint.addView(hintSign, LinearLayout.LayoutParams(dp(18), dp(18)).apply { marginEnd = dp(10) }); hint.addView(hintText)
        hint.addView(hintLevel, LinearLayout.LayoutParams(dp(96), dp(10)).apply { marginStart = dp(12) })
        addView(hint, LayoutParams(-2, dp(40), Gravity.CENTER_HORIZONTAL or Gravity.TOP))
        picture.holder.addCallback(object : SurfaceHolder.Callback {
            override fun surfaceCreated(h: SurfaceHolder) { file?.show(h.surface) }
            override fun surfaceChanged(h: SurfaceHolder, f: Int, w: Int, x: Int) = Unit
            override fun surfaceDestroyed(h: SurfaceHolder) { file?.show(null) }
        })
        picture.visibility = GONE
    }

    /** The same dark, floating ground as the bar has, a little of the picture still seen through it. */
    private fun glass(v: ImageView) = v.apply { background = ui.press(floating(dp(24f), GLASS), dp(24f)) }

    // --- Coming and going ---

    fun open(p: Playing, whole: Boolean = false) {
        if (isOpen && !inFront) {
            if (film === p) { ui.sheets.closeAll(under); return }
            // Another one is opened from a page that lies over this one.
            val old = page; isOpen = false; under = -1
            if (old != null) { old.pause(); leavePage(old) }
        }
        if (film !== p || !isOpen) { fit = 0 to 0; turned = false; filled = false; fillSign(); if (p is FilePlay && p.job.seen in 5000 until p.job.length - 5000) { val at = p.job.seen; postDelayed({ if (film === p && isOpen) say(Look.CLOCK, "Goes on at ${clock(at)}", 1600) }, 500) } }
        if (!isOpen) wasFlat = ui.resources.configuration.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE
        film = p; this.whole = whole
        Now.watcher = ::look
        Now.begin(ui, p)
        locked = false; unlock.visibility = INVISIBLE
        val video = file?.isSound == false
        setBackgroundColor(if (page != null) 0 else if (video) 0xFF000000.toInt() else Look.BG)
        sky.visibility = if (page == null && !video) VISIBLE else GONE
        picture.visibility = if (video) VISIBLE else GONE
        cover.visibility = if (page == null && !video) VISIBLE else GONE
        for (v in listOf(rotate, small, fill)) v.visibility = if ((page != null || video) && !(v === small && file?.job?.locked == true)) VISIBLE else GONE
        isOpen = true
        front()
    }

    private fun front() {
        under = -1
        descendantFocusability = FOCUS_AFTER_DESCENDANTS
        appear(true)
        ui.played(true)
        buttons(true)
        look()
    }

    /** A page comes to lie over the player, over `pages` others: fingers, keys and the screen are the page's from now on, and what plays goes on. */
    fun cover(pages: Int) {
        if (!inFront) return
        under = pages
        leave()
    }

    /** That page is gone again: the player is there as it was. */
    fun uncover(pages: Int) {
        if (!isOpen || inFront || pages > under) return
        if (file?.isSound == false) picture.visibility = VISIBLE
        fit = 0 to 0; turned = false
        front()
    }

    /** The owner closes it: what plays ends with it, except a page's, which only stops. */
    fun close() {
        if (!isOpen) return
        val p = film
        away()
        if (p is FilePlay) Now.end(p) else if (p is PagePlay) { p.pause(); leavePage(p) }
    }

    /** The page or its video is gone; there is nothing left to tell it. */
    fun lost() { val p = page; if (isOpen && p != null) { p.taken = false; away(); if (whole || ui.isFull) ui.unfull(p.tab, whole) } }

    private fun leavePage(p: PagePlay) { Engine.ask("player", "to" to "leave") { }; p.taken = false; ui.unfull(p.tab, whole) }

    /** Our buttons go, the video stays as large as it is with the site's own. */
    private fun leaveToSite() { val p = page ?: return; if (whole) { away(); p.taken = false; Engine.ask("player", "to" to "leave") { } } else { away(); leavePage(p) } }

    /** It goes on without its picture. */
    private fun onlySound() {
        val p = film ?: return
        away()
        if (p is PagePlay) leavePage(p)
        Sound.begin(ui)
        ui.say("“${p.title.take(40)}” goes on", "Pause") { p.pause() }
    }

    private fun away() {
        val seen = inFront
        isOpen = false; tiny = false; under = -1
        Now.watcher = {}
        if (seen) leave() else ui.played(false)
    }

    @SuppressLint("SourceLockedOrientationActivity") // for less than a second, then the phone decides again
    private fun leave() {
        // A finger that is still on it lets go: nothing runs at twice the speed for ever, and no line is dragged on.
        val now = android.os.SystemClock.uptimeMillis()
        MotionEvent.obtain(now, now, MotionEvent.ACTION_CANCEL, 0f, 0f, 0).let { super.dispatchTouchEvent(it); it.recycle() }
        removeCallbacks(tick); removeCallbacks(hide); waiting = false; glance(-1); fast = 0f
        descendantFocusability = FOCUS_BLOCK_DESCENDANTS; clearFocus()
        appear(false)
        picture.visibility = GONE
        // Back to how the phone was held. Left to itself, Android can keep the screen lying until the phone is moved.
        if (width > height && !wasFlat) { ui.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT; ui.window.decorView.postDelayed({ if (!inFront) ui.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }, 900) }
        else ui.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        ui.window.attributes = ui.window.attributes.apply { screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE }
        ui.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        ui.played(false)
    }

    /** Back: first what lies over the picture. */
    fun back() { if (locked) buttonsOrLock() else close() }

    /** In the small window there is no room for buttons; Android shows its own. */
    fun small(on: Boolean) { tiny = on; words(); if (on) { removeCallbacks(hide); buttons(false) } else if (inFront) buttons(true) }
    /** A film from the private folder is seen nowhere but in the open app. */
    val secret get() = isOpen && file?.job?.locked == true
    val floats get() = inFront && !secret && film?.going == true && (page != null || file?.isSound == false)
    val shape get() = film?.takeIf { x -> x.wide > 0 && x.high > 0 }?.let { x -> android.util.Rational(x.wide, x.high) }
    /** The app was left and there is no small window: a picture nobody sees stops. */
    fun unseen() { if (isOpen && file?.isSound != true) film?.pause() }

    // --- What is seen ---

    /** Moves clock and line on while they are seen: with each second, and oftener in a short film. */
    private val tick = Runnable { beat() }
    private fun beat() {
        removeCallbacks(tick)
        val p = film ?: return
        p.look(); time()
        if (inFront && shown && !tiny && p.going) postDelayed(tick, if (p.length in 1..60_000) 200 else ((1000 - p.at % 1000) / p.speed).toLong().coerceIn(100, 1000) + 10)
    }
    private var fit = 0 to 0
    private var turned = false
    private var wasFlat = false

    private fun time() {
        val p = film ?: return
        if (dragging || way == 3) return
        now.put(clock(p.at))
        all.put(if (p.live) "Live" else if (p.length > 0) (if (countsDown) "−${clock(p.length - p.at)}" else clock(p.length)) else "")
        bar.isEnabled = p.length > 0
        if (p.length > 0) { bar.progress = (p.at * 1000 / p.length).toInt(); bar.secondaryProgress = (p.ahead * 1000 / p.length).toInt().coerceAtMost(1000); "${clock(p.at)} of ${clock(p.length)}".let { if (bar.stateDescription != it) bar.stateDescription = it } }
    }

    private fun look() {
        val p = film ?: return
        if (!inFront) return
        name.put(p.title); site.put(p.from); site.visibility = if (p.from.isEmpty()) GONE else VISIBLE
        val does = if (p.going) "Pause" else if (p.ended) "Play again" else "Play"
        if (turn.contentDescription != does) { turn.contentDescription = does; turn.setImageDrawable(if (p.going) pauseSign else if (p.ended) againSign else playSign) }
        turn.alpha = if (p.waits) .5f else 1f
        words.put(p.broken)
        middle.visibility = if (p.broken.isEmpty()) VISIBLE else INVISIBLE
        unmute.visibility = if (p.muted) VISIBLE else GONE
        subs.visibility = if ((p as? PagePlay)?.subs?.isNotEmpty() == true) VISIBLE else GONE
        (p as? PagePlay).let { v -> fine.visibility = if (v?.sizes?.isNotEmpty() == true) VISIBLE else GONE; if (v != null) { val s = PagePlay.SIZES[v.size] ?: "Auto"; fine.put(s); fine.contentDescription = "Quality, $s" } }
        keep.visibility = if (p is PagePlay && !Address.host(p.tab.url).endsWith("youtube.com")) VISIBLE else GONE
        words()
        before.visibility = if (p.hasPrevious || p.hasNext) VISIBLE else GONE; after.visibility = before.visibility
        before.alpha = if (p.hasPrevious) 1f else .35f; after.alpha = if (p.hasNext) 1f else .35f
        sleep.visibility = if (Now.until > 0) VISIBLE else GONE
        tools.visibility = if (listOf(unmute, sleep, subs, keep).any { it.visibility == VISIBLE }) VISIBLE else GONE
        // Upright there is room for the most needed ones; the others are under "More".
        val flat = width > height; latch.visibility = if (flat) VISIBLE else GONE
        ears.visibility = if (flat && file?.job?.locked != true) VISIBLE else GONE
        pace.put("${"%.2f".format(java.util.Locale.ROOT, p.speed).trimEnd('0').trimEnd('.')}×")
        if (cover.visibility == VISIBLE) { val b = p.cover; if (b != null) cover.setImageBitmap(b) else cover.setImageDrawable(InsetDrawable(Icon(ui, Look.MUSIC, 56, Look.ACCENT), dp(92))) }
        if (p.going) ui.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) else ui.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        if (p.wide > 0 && p.high > 0 && fit != p.wide to p.high) {
            fit = p.wide to p.high
            size()
            // A wide picture lies across the screen once; after that the owner's turning counts.
            if (!turned) { turned = true; if (p.wide > p.high) ui.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE }
        }
        ui.mayFloat()
        beat()
        if (p.going && shown && !dragging) { if (!waiting) stay() } else if (!p.going) { removeCallbacks(hide); waiting = false; if (!locked && !tiny && !shown) buttons(true) }
    }

    /** Subtitles, above the buttons while those are there. */
    private fun words() {
        val t = (film as? PagePlay)?.text ?: ""
        said.put(t); said.visibility = if (t.isEmpty()) GONE else VISIBLE
        said.maxWidth = (width * .86f).toInt()
        said.textSize = if (tiny) 9f else if (shown && width > height) 14f else 17f
        val under = if (tiny) dp(4) else pad.bottom + if (shown) dp(if (width > height) 116 else 136) else dp(28)
        (said.layoutParams as LayoutParams).let { if (it.bottomMargin != under) { it.bottomMargin = under; said.layoutParams = it } }
    }

    /** The picture as large as it fits, never stretched. */
    private fun size() {
        val (w, h) = fit
        if (w == 0 || width == 0 || file == null) return
        val share = (width / w.toFloat() to height / h.toFloat()).let { (a, b) -> if (filled) maxOf(a, b) else minOf(a, b) }
        picture.layoutParams = (picture.layoutParams as LayoutParams).apply { width = (w * share).toInt(); height = (h * share).toInt() }
    }
    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) { super.onSizeChanged(w, h, ow, oh); post { size(); room() } }

    private var filled = false
    private fun fillSign() { fill.contentDescription = if (filled) "Show the whole picture" else "Fill the screen"; fill.setImageDrawable(sign(Look.WIDE, 20, if (filled) Look.ACCENT else Look.TEXT)) }
    /** The picture without a rim: what is too much of it lies outside of the screen. */
    private fun fill(on: Boolean) {
        if (on == filled || cover.visibility == VISIBLE) return
        filled = on; fillSign()
        if (page != null) Engine.ask("player", "to" to "fill", "value" to on) { } else size()
        say(Look.WIDE, if (on) "Fills the screen" else "The whole picture")
    }

    /** The film at this place, above the line; only for files, a page's film would have to be loaded there. */
    private fun glance(at: Long, share: Float = 0f) {
        val j = file?.job?.takeIf { at >= 0 && cover.visibility != VISIBLE } ?: run { scouted.set(-1); if (glimpse.visibility == VISIBLE) glimpse.visibility = INVISIBLE; return }
        val upright = fit.second > fit.first; val w = dp(if (upright) 72 else 160); val h = dp(if (upright) 128 else 90)
        val left = panel.left + bar.left + bar.paddingLeft + (bar.width - bar.paddingLeft - bar.paddingRight) * share - w / 2
        glimpse.layoutParams = (glimpse.layoutParams as LayoutParams).apply { width = w; height = h; bottomMargin = lower.height + dp(8) }
        glimpse.translationX = left.coerceIn(pad.left + dp(12f), (width - pad.right - w).toFloat() - dp(12f))
        if (scouted.getAndSet(at) >= 0) return // the one on its way takes the newest wish next
        scout.execute {
            val r = android.media.MediaMetadataRetriever()
            try {
                r.setDataSource(context.applicationContext, j.file)
                var done = -1L
                while (true) {
                    val want = scouted.get(); if (want < 0 || want == done) { if (want < 0 || scouted.compareAndSet(want, -1)) break; continue }
                    done = want
                    val b = r.getScaledFrameAtTime(want * 1000, android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC, w, h)
                    if (b != null) post { if (dragging || way == 3) { glimpse.setImageBitmap(b); glimpse.visibility = VISIBLE } }
                }
            } catch (_: Exception) { scouted.set(-1) } finally { r.release() }
        }
    }

    private val pad = android.graphics.Rect()
    /** What the camera and Android's gestures take from the edges. */
    fun room(l: Int, t: Int, r: Int, b: Int) { pad.set(l, t, r, b); room() }
    private fun room() {
        val flat = width > height
        upper.setPadding(pad.left + dp(12), pad.top + dp(8), pad.right + dp(12), 0)
        // On a wide screen the line stays within a hand's reach.
        val side = maxOf(dp(12), (width - pad.left - pad.right - dp(760)) / 2)
        lower.setPadding(pad.left + side, 0, pad.right + side, pad.bottom + dp(if (flat) 4 else 12))
        hint.layoutParams = (hint.layoutParams as LayoutParams).apply { topMargin = pad.top + dp(80) }
        val square = dp(if (flat) 150 else 240)
        cover.layoutParams = (cover.layoutParams as LayoutParams).apply { width = square; height = square; bottomMargin = if (flat) dp(60) else dp(180) }
        middle.layoutParams = (middle.layoutParams as LayoutParams).apply { topMargin = if (cover.visibility == VISIBLE) dp(if (flat) 110 else 160) else if (flat) -dp(26) else 0 }
    }

    private var waiting = false
    private val hide = Runnable { waiting = false; if (film?.going == true && !listening() && cover.visibility != VISIBLE) buttons(false) }
    /** For someone who hears the screen the buttons stay. */
    private fun listening() = ui.getSystemService(android.view.accessibility.AccessibilityManager::class.java).isTouchExplorationEnabled
    private fun stay() { removeCallbacks(hide); waiting = true; postDelayed(hide, 3000) }
    private fun buttons(on: Boolean) {
        shown = on; words()
        buttons.animate().cancel()
        if (on) { beat(); buttons.visibility = VISIBLE; buttons.animate().alpha(1f).setDuration(Motion.QUICK).withEndAction(null).start(); stay() }
        else buttons.animate().alpha(0f).setDuration(Motion.QUICK).withEndAction { buttons.visibility = INVISIBLE }.start()
    }
    private fun lock(on: Boolean) { locked = on; unlock.visibility = INVISIBLE; buttons(!on); if (on) say(Look.LOCK, "Locked") }
    private val relock = Runnable { unlock.visibility = INVISIBLE }
    private fun buttonsOrLock() { if (!locked) buttons(!shown) else { unlock.visibility = VISIBLE; removeCallbacks(relock); postDelayed(relock, 3000) } }

    private val unsay = Runnable { hint.appear(false) }
    /** `level`: a line for it. `side`: at the left (-1) or right (1), where the finger tapped. */
    private fun say(icon: String, words: String, time: Long = 700, level: Float = -1f, side: Int = 0) {
        hintSign.setImageDrawable(sign(icon, 18)); hintText.text = words
        hintLevel.visibility = if (level < 0) GONE else VISIBLE; hintLevel.share = level
        val to = if (side == 0) Gravity.CENTER_HORIZONTAL or Gravity.TOP else (if (side < 0) Gravity.START else Gravity.END) or Gravity.CENTER_VERTICAL
        hint.layoutParams = (hint.layoutParams as LayoutParams).apply { gravity = to; topMargin = if (side == 0) pad.top + dp(80) else 0; marginStart = width / 8; marginEnd = marginStart }
        hint.appear(true); removeCallbacks(unsay); postDelayed(unsay, time)
    }

    /** Taps that follow each other are counted together. */
    private var ran = 0
    private var ranAt = 0L
    private fun skip(s: Int, side: Int = 0) {
        val p = film ?: return
        if (p.length <= 0 && !p.live) return
        p.look()
        p.seek((p.at + s * 1000).coerceAtLeast(0).let { if (p.length > 0) it.coerceAtMost(p.length) else it })
        val time = android.os.SystemClock.uptimeMillis()
        ran = if (time - ranAt < 900 && ran * s > 0) ran + s else s
        ranAt = time
        say(if (s < 0) Look.BACK10 else Look.ON10, if (side == 0) clock(p.at) else "${kotlin.math.abs(ran)} s", side = side); time(); if (shown) stay()
    }

    private fun speeds() {
        val p = film ?: return
        ui.choose("Speed", listOf("0.5", "0.75", "1", "1.25", "1.5", "1.75", "2", "3").map { it to if (it == "1") "Normal" else "$it×" }, pace.text.removeSuffix("×").toString()) { p.pace(it.toFloat()); stay() }
    }

    private fun left() = ((Now.until - android.os.SystemClock.uptimeMillis() + 59_999) / 60_000).coerceAtLeast(1)
    private fun sleeping() = ui.choose("Stop after", listOf("0" to if (Now.until > 0) "Off (${left()} min left)" else "Off", "15" to "15 minutes", "30" to "30 minutes", "45" to "45 minutes", "60" to "1 hour", "120" to "2 hours"), if (Now.until > 0) "" else "0") {
        Now.stopIn(it.toInt()); if (it != "0") say(Look.MOON, "Stops in $it min"); stay()
    }

    /** What is seldom needed, or has no room. */
    private fun more() {
        val p = film ?: return
        val f = file; val video = cover.visibility != VISIBLE; val col = ui.cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
        fun item(icon: String, name: String, note: String = "", act: () -> Unit) = col.addView(ui.cards.item(Icon(ui, icon, 20, Look.SOFT), name, note) { ui.cards.close(true); act() })
        item(Look.MOON, "Stop after a time", if (Now.until > 0) "${left()} min left" else "") { sleeping() }
        if (f != null) item(Look.AGAIN, "Repeat", AGAINS[f.again]) { ui.choose("Repeat", AGAINS.mapIndexed { i, n -> "$i" to n }.filter { it.first != "2" || p.hasNext || p.hasPrevious }, "${f.again}") { f.again = it.toInt() } }
        if (f != null && (p.hasNext || p.hasPrevious)) item(Look.LIST, "What plays next", "${f.names.size} files") { upNext(f) }
        if (f != null && video && f.job.file != null && !f.job.locked) item(Look.PICTURE, "Save this picture") { still(f) }
        if (latch.visibility != VISIBLE) item(Look.LOCK, "Lock the buttons") { lock(true) }
        if (ears.visibility != VISIBLE && f?.job?.locked != true) item(Look.EARS, "Only the sound, in the background") { onlySound() }
        if (page != null) item(Look.GLOBE, "The site’s own buttons") { leaveToSite() }
        ui.cards.open(col)
    }
    private fun upNext(f: FilePlay) = ui.choose("What plays next", f.names.mapIndexed { i, n -> "$i" to n }.let { l -> l.subList((f.place - 3).coerceAtLeast(0), l.size).take(40) }, "${f.place}") { f.go(it.toInt()); stay() }
    /** The picture that is seen right now, as a file in Downloads. */
    private fun still(f: FilePlay) {
        val j = f.job; f.look(); val at = f.at
        scout.execute {
            val r = android.media.MediaMetadataRetriever()
            val b = try { r.setDataSource(context.applicationContext, j.file); r.getFrameAtTime(at * 1000, android.media.MediaMetadataRetriever.OPTION_CLOSEST) } catch (_: Exception) { null } finally { r.release() }
            post { if (b == null) ui.say("There is no picture here") else ui.saveAs("${f.title} ${clock(at).replace(':', '.')}.jpg", "image/jpeg") { b.compress(android.graphics.Bitmap.CompressFormat.JPEG, 94, it) } }
        }
    }

    // --- The finger ---

    /** Held, it runs twice as fast; this is how fast it was before. */
    private var fast = 0f
    private var swallow = false
    private val pinch = android.view.ScaleGestureDetector(ui, object : android.view.ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScaleBegin(d: android.view.ScaleGestureDetector): Boolean { way = -1; return !locked }
        override fun onScale(d: android.view.ScaleGestureDetector): Boolean { if (d.scaleFactor > 1.12f) { fill(true); return true }; if (d.scaleFactor < .9f) { fill(false); return true }; return false }
    })

    private var way = 0 // 0 none, 1 light, 2 sound, 3 through the video
    private var from = 0f
    private var origin = 0L
    private var goal = 0L
    init { pinch.isQuickScaleEnabled = false } // two taps are ten seconds here
    private val finger = GestureDetector(ui, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent): Boolean { way = 0; return true }
        private fun side(e: MotionEvent) = if (e.x < width * .35f) -1 else if (e.x > width * .65f) 1 else 0
        override fun onSingleTapUp(e: MotionEvent): Boolean {
            // Further taps after two: ten seconds more with each.
            val s = side(e)
            swallow = !locked && s != 0 && ran * s > 0 && android.os.SystemClock.uptimeMillis() - ranAt < 650
            if (swallow) skip(10 * s, s)
            return true
        }
        override fun onSingleTapConfirmed(e: MotionEvent): Boolean { if (swallow) swallow = false else buttonsOrLock(); return true }
        override fun onDoubleTap(e: MotionEvent): Boolean {
            if (locked || film?.broken?.isNotEmpty() != false) return true
            val s = side(e)
            if (s == 0) film?.turn() else skip(10 * s, s)
            return true
        }
        override fun onLongPress(e: MotionEvent) {
            val p = film ?: return
            if (locked || !p.going || p.live || way != 0 || cover.visibility == VISIBLE) return
            fast = p.speed; way = -1
            performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
            p.pace(2f); say(Look.ON10, "2× while you hold", 600_000)
        }
        override fun onScroll(a: MotionEvent?, b: MotionEvent, dx: Float, dy: Float): Boolean {
            val p = film ?: return true
            // Android's own gestures begin at the edges.
            if (a == null || locked || way < 0 || p.broken.isNotEmpty()) return true
            if (way == 0) {
                if (a.y < dp(48) || a.y > height - dp(48)) { way = -1; return true }
                if (abs(b.x - a.x) > abs(b.y - a.y)) { if (p.length <= 0) { way = -1; return true }; way = 3; p.look(); origin = p.at; goal = p.at }
                else if (cover.visibility == VISIBLE) { way = -1; return true }
                else if (a.x < width / 2) { way = 1; from = ui.window.attributes.screenBrightness.takeIf { it >= 0 } ?: (runCatching { android.provider.Settings.System.getInt(ui.contentResolver, android.provider.Settings.System.SCREEN_BRIGHTNESS) }.getOrDefault(128) / 255f) }
                else { way = 2; from = sound.getStreamVolume(AudioManager.STREAM_MUSIC) / sound.getStreamMaxVolume(AudioManager.STREAM_MUSIC).toFloat() }
            }
            val up = (a.y - b.y) / (height * .7f)
            when (way) {
                1 -> { val v = (from + up).coerceIn(.01f, 1f); ui.window.attributes = ui.window.attributes.apply { screenBrightness = v }; say(Look.SUN, "${(v * 100).toInt()}%", level = v) }
                2 -> { val v = (from + up).coerceIn(0f, 1f); val most = sound.getStreamMaxVolume(AudioManager.STREAM_MUSIC); runCatching { sound.setStreamVolume(AudioManager.STREAM_MUSIC, Math.round(v * most), 0) }; say(if (v == 0f) Look.MUTE else Look.SOUND, "${(v * 100).toInt()}%", level = v) }
                // The width of the screen is a minute and a half, or all of what is shorter.
                3 -> { goal = (origin + ((b.x - a.x) / width * minOf(90_000L, p.length)).toLong()).coerceIn(0, p.length); now.text = clock(goal); bar.progress = (goal * 1000 / p.length).toInt(); if (shown) glance(goal, goal / p.length.toFloat()); say(if (goal < origin) Look.BACK10 else Look.ON10, "${clock(goal)}  ${if (goal < origin) "−" else "+"}${clock(abs(goal - origin))}") }
            }
            return true
        }
    })

    private var begun = false
    /** Two fingers are heard wherever they are put, on the buttons too. */
    override fun dispatchTouchEvent(e: MotionEvent): Boolean { if (!finds(inFront, e)) return false; if (e.actionMasked == MotionEvent.ACTION_DOWN) begun = false; pinch.onTouchEvent(e); return super.dispatchTouchEvent(e) }
    override fun onInterceptTouchEvent(e: MotionEvent) = e.pointerCount > 1 && !locked

    @SuppressLint("ClickableViewAccessibility") // every gesture has a button too
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (e.pointerCount > 1) way = -1
        // A touch that was taken from a button has no beginning here, and is nothing but two fingers.
        if (e.actionMasked == MotionEvent.ACTION_DOWN) begun = true
        if (begun) finger.onTouchEvent(e)
        if (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL) { if (way == 3 && e.actionMasked == MotionEvent.ACTION_UP) film?.seek(goal); way = 0; glance(-1); if (fast > 0f) { film?.pace(fast); fast = 0f; removeCallbacks(unsay); unsay.run() } }
        return true
    }
}
