package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import androidx.core.view.ViewCompat
import java.io.File
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlin.math.sin

/** Where the free stars stand (G6): six in a row, each a little off its place, always the same way. */
object Places {
    const val ACROSS = 6
    /** Gives each a place of its own: one without (-1), or that wants a taken one, gets the first free. */
    fun settle(wanted: List<Int>): List<Int> {
        val taken = HashSet<Int>()
        val kept = wanted.map { it in 0 until 600 && taken.add(it) }
        return wanted.mapIndexed { i, w -> if (kept[i]) w else generateSequence(0) { it + 1 }.first(taken::add) }
    }
    /** From -1 to 1, always the same for the same place. */
    fun swing(place: Int): Float { val x = sin(place * 127.1 + 11.7) * 43758.5453; return ((x - Math.floor(x)) * 2 - 1).toFloat() }
    /** How many news a title speaks of: "Inbox (3)" says three. */
    fun news(title: String) = Regex("\\((\\d{1,5})\\+?\\)").find(title)?.groupValues?.get(1)?.toInt() ?: 0
}

/** The pictures of pinned sites, kept in the app's own folder while they are pinned. */
object Signs {
    private val known = HashMap<String, Bitmap?>()
    private val asked = HashSet<String>()
    private fun site(t: Tab) = Address.site(t.pin ?: t.url)
    private fun folder(c: Context) = File(c.filesDir, "signs")
    private fun file(c: Context, site: String) = File(folder(c), named(site))
    private fun named(site: String) = java.security.MessageDigest.getInstance("SHA-256").digest(site.toByteArray()).take(12).joinToString("") { "%02x".format(it) } + ".png"

    /** Nothing is fetched or kept for a private tab; it has its first letter. */
    fun of(c: Context, t: Tab): Bitmap? = if (t.private) null else known.getOrPut(site(t)) { file(c, site(t)).takeIf { it.exists() }?.let { runCatching { android.graphics.BitmapFactory.decodeFile(it.path) }.getOrNull() } }

    /** Gets the icon of a pinned tab that has none yet, once its page is there. */
    fun want(ui: MainActivity, t: Tab, then: () -> Unit) {
        val site = site(t)
        if (t.private || t.pin == null || t.session == null || t.progress < 100 || of(ui, t) != null || !asked.add(site)) return
        Pin.picture(ui, t) { b ->
            if (b == null || t.pin == null) return@picture
            val side = ui.dp(56)
            val small = Bitmap.createScaledBitmap(b, side, side * b.height / b.width.coerceAtLeast(1), true)
            known[site] = small
            runCatching { folder(ui).mkdirs(); file(ui, site).outputStream().use { small.compress(Bitmap.CompressFormat.PNG, 100, it) } }
            then()
        }
    }

    /** What is not pinned any more leaves nothing behind. */
    fun tidy(c: Context, open: List<Tab>) {
        val sites = open.filter { it.pin != null && !it.private }.map(::site).toSet()
        known.keys.retainAll(sites); asked.retainAll(sites)
        val names = sites.map(::named).toSet()
        folder(c).listFiles()?.forEach { if (it.name !in names) it.delete() }
    }

    /** Draws it, or the first letter of the site in a ring. */
    fun draw(canvas: Canvas, c: Context, t: Tab, x: Float, y: Float, size: Float, color: Int, share: Float = 1f) {
        val p = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        val b = of(c, t)
        if (b != null) {
            p.alpha = (255 * share).toInt()
            val s = canvas.save()
            canvas.clipPath(Path().apply { addRoundRect(x - size / 2, y - size / 2, x + size / 2, y + size / 2, size / 5, size / 5, Path.Direction.CW) })
            canvas.drawBitmap(b, null, android.graphics.RectF(x - size / 2, y - size / 2, x + size / 2, y + size / 2), p)
            canvas.restoreToCount(s)
            return
        }
        p.color = 0xFFFFFFFF.toInt(); p.alpha = (0x3D * share).toInt(); p.style = Paint.Style.STROKE; p.strokeWidth = c.dp(1f)
        canvas.drawCircle(x, y, size / 2, p)
        p.style = Paint.Style.FILL; p.color = color; p.alpha = (255 * share).toInt(); p.textSize = size * .52f; p.typeface = Look.font(c, 600); p.textAlign = Paint.Align.CENTER
        canvas.drawText(Address.site(t.pin ?: t.url).take(1).uppercase().ifEmpty { "·" }, x, y - (p.ascent() + p.descent()) / 2, p)
    }
}

/**
 * The pinned tabs (G5, G6): stars of their own above the trail. A tap opens one, holding it opens its menu,
 * and pulling it after holding moves it to another place; `moved` is told.
 */
@SuppressLint("ViewConstructor")
class FreeStars(c: Context, private val on: Trail.Actions, private val moved: () -> Unit) : ViewGroup(c) {
    private var tabs = emptyList<Tab>()
    private var rows = emptyList<Int>()
    private val high = dp(58)
    private val side = dp(48)
    private val slop = ViewConfiguration.get(c).scaledTouchSlop
    private var touching = false
    private var held: Star? = null
    private var pulled = false
    private var from = 0f to 0f
    private val run = Spring(420f, .8f) { left -> for (i in 0 until childCount) (getChildAt(i) as Star).let { it.translationX = it.dx * left / 100; it.translationY = it.dy * left / 100 } }

    fun fill(pins: List<Tab>, active: Tab) {
        run.halt()
        tabs = pins; rows = pins.map { it.place / Places.ACROSS }.distinct().sorted()
        removeAllViews()
        for (t in pins) addView(Star(t, t === active))
        visibility = if (pins.isEmpty()) GONE else VISIBLE
        requestLayout()
    }

    /** The middle of a tab's star, in this view. */
    fun middle(id: Int): Pair<Float, Float>? = (0 until childCount).map { getChildAt(it) as Star }.find { it.tab.id == id }?.let { it.left + it.width / 2f to it.top + it.height / 2f }

    fun middles() = (0 until childCount).map { getChildAt(it).let { s -> s.left + s.width / 2f to s.top + s.height / 2f } }

    private fun cell() = (width.takeIf { it > 0 } ?: measuredWidth) / Places.ACROSS
    private fun x(place: Int) = cell() * (place % Places.ACROSS) + (cell() - side) / 2 + (Places.swing(place + 1) * ((cell() - side) / 2).coerceIn(0, dp(6))).toInt()
    private fun y(place: Int) = high * rows.indexOf(place / Places.ACROSS) + dp(5) + (Places.swing(place + 77) * dp(5)).toInt()

    override fun onMeasure(w: Int, h: Int) {
        val exact = MeasureSpec.makeMeasureSpec(side, MeasureSpec.EXACTLY)
        for (i in 0 until childCount) getChildAt(i).measure(exact, exact)
        setMeasuredDimension(MeasureSpec.getSize(w), high * rows.size + dp(8))
    }
    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        for (i in 0 until childCount) (getChildAt(i) as Star).let { s -> val a = x(s.tab.place); val o = y(s.tab.place); s.layout(a, o, a + side, o + side) }
    }

    /** To a place; whoever stands there comes to this one's. From where each was drawn it goes there. */
    private fun put(star: Star, place: Int) {
        val all = (0 until childCount).map { getChildAt(it) as Star }
        val were = all.associateWith { it.left + it.translationX to it.top + it.translationY }
        if (place in 0 until 600 && place != star.tab.place) {
            all.find { it.tab.place == place }?.tab?.place = star.tab.place
            star.tab.place = place
            rows = tabs.map { it.place / Places.ACROSS }.distinct().sorted()
        }
        for ((s, at) in were) { s.dx = at.first - x(s.tab.place); s.dy = at.second - y(s.tab.place) }
        requestLayout()
        if (Motion.swings) { run.put(100f); run.run(0f) } else run.put(0f)
        moved()
    }

    private fun step(star: Star, across: Int, down: Int): Boolean {
        val p = star.tab.place
        val col = p % Places.ACROSS + across
        val row = rows.indexOf(p / Places.ACROSS) + down
        if (col !in 0 until Places.ACROSS || row !in 0..rows.size) return false
        put(star, (rows.getOrNull(row) ?: (rows.last() + 1)) * Places.ACROSS + col)
        return true
    }

    private fun lift(star: Star): Boolean {
        // Without a finger (TalkBack, a keyboard) holding can only mean the menu.
        if (!touching) { on.held(star.tab); return true }
        held = star; pulled = false
        star.bringToFront(); star.setPressed(false)
        parent.requestDisallowInterceptTouchEvent(true)
        return true
    }

    override fun dispatchTouchEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_DOWN) { touching = true; from = e.x to e.y }
        if (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL) post { touching = false }
        val s = held ?: return super.dispatchTouchEvent(e)
        val (x, y) = e.x - from.first to e.y - from.second
        when (e.actionMasked) {
            MotionEvent.ACTION_MOVE -> { if (hypot(x, y) > slop) pulled = true; if (pulled) { s.translationX = x; s.translationY = y; s.alpha = .85f } }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                held = null; s.alpha = 1f
                // The star itself still waits for the end of its touch.
                val c = MotionEvent.obtain(e); c.action = MotionEvent.ACTION_CANCEL; super.dispatchTouchEvent(c); c.recycle()
                if (!pulled) on.held(s.tab)
                else if (e.actionMasked == MotionEvent.ACTION_CANCEL) put(s, s.tab.place)
                else {
                    val col = ((s.left + x - (cell() - side) / 2f) / cell()).roundToInt().coerceIn(0, Places.ACROSS - 1)
                    val row = ((s.top + y - dp(5)) / high).roundToInt().coerceIn(0, rows.size)
                    put(s, (rows.getOrNull(row) ?: (rows.last() + 1)) * Places.ACROSS + col)
                }
            }
        }
        return true
    }

    /** One of them: its icon, and whether it is open, asleep, playing or has news. */
    private inner class Star(val tab: Tab, private val now: Boolean) : View(context) {
        var dx = 0f
        var dy = 0f
        private val p = Paint(Paint.ANTI_ALIAS_FLAG)

        init {
            val says = listOfNotNull(tab.name, "pinned", if (now) "open now" else if (tab.session == null) "asleep" else "open", if (tab.playing && !tab.muted) "playing" else null, if (tab.news) "something new" else null)
            contentDescription = says.joinToString()
            background = context.press(null, dp(24f))
            isFocusable = true
            setOnClickListener { on.pick(tab) }
            setOnLongClickListener { lift(this) }
            for ((name, by) in STEPS) ViewCompat.addAccessibilityAction(this, "Move $name") { _, _ -> step(this, by.first, by.second) }
            setOnKeyListener { _, code, e ->
                val by = when (code) { KeyEvent.KEYCODE_DPAD_LEFT -> "left"; KeyEvent.KEYCODE_DPAD_RIGHT -> "right"; KeyEvent.KEYCODE_DPAD_UP -> "up"; KeyEvent.KEYCODE_DPAD_DOWN -> "down"; else -> null }?.let(STEPS::getValue)
                by != null && e.isShiftPressed && (e.action != KeyEvent.ACTION_DOWN || step(this, by.first, by.second))
            }
        }

        override fun onDraw(canvas: Canvas) {
            val x = width / 2f; val y = height / 2f - dp(2f)
            val asleep = tab.session == null
            Signs.draw(canvas, context, tab, x, y, dp(26f), if (now) Look.ACCENT else Look.SOFT, if (asleep && !now) .45f else 1f)
            if (now) { p.style = Paint.Style.STROKE; p.strokeWidth = dp(1f); p.color = Look.accent(0x66); canvas.drawCircle(x, y, dp(20f), p) }
            val low = y + dp(if (now) 20f else 18f)
            p.style = Paint.Style.FILL
            if (tab.playing && !tab.muted) {
                p.color = Look.ACCENT
                for ((i, h) in BARS.withIndex()) canvas.drawRoundRect(x + dp(-5f + 4 * i), low + dp(3f - h), x + dp(-3f + 4 * i), low + dp(3f), dp(1f), dp(1f), p)
            } else if (!asleep || now) { p.color = if (now) Look.ACCENT else Look.NODE; canvas.drawCircle(x, low, dp(2.2f), p) }
            if (tab.news) { p.color = Look.ACCENT; canvas.drawCircle(x + dp(14f), y - dp(14f), dp(3.5f), p) }
        }
    }

    private companion object {
        val STEPS = mapOf("left" to (-1 to 0), "right" to (1 to 0), "up" to (0 to -1), "down" to (0 to 1))
        val BARS = floatArrayOf(5f, 9f, 6f)
    }
}
