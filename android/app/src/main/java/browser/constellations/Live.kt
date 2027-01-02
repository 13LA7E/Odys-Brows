package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.drawable.BitmapDrawable
import android.os.SystemClock
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import org.json.JSONObject

/** The film a page is about, as `video.js` tells of it when something changes. Between that its place is counted on. */
class Film(o: JSONObject) {
    val length = ms(o, "length")
    val live = o.optBoolean("live")
    val going = o.optBoolean("going")
    val ended = o.optBoolean("ended")
    val guarded = o.optBoolean("guarded")
    private val at = ms(o, "at")
    private val rate = o.optDouble("rate", 1.0).takeIf { it.isFinite() } ?: 1.0
    private val since = SystemClock.elapsedRealtime()
    val now get() = (at + if (going) ((SystemClock.elapsedRealtime() - since) * rate).toLong() else 0).let { if (length > 0) it.coerceAtMost(length) else it }
    private fun ms(o: JSONObject, n: String) = ((o.optDouble(n, 0.0).takeIf { it.isFinite() && it >= 0 && it < 1e9 } ?: 0.0) * 1000).toLong()
}

/** A button of the pill or its card. */
class Act(val sign: String, val name: String, val run: () -> Unit)

/**
 * One thing that goes on right now: what plays, what is being downloaded, the camera in use, an article being read, a page in another
 * language. `share` from 0 to 1, below 0 when nobody knows. `acts`: the other buttons it has in the card; `side` is the one that stands in the pill too.
 */
class Live(val of: Any, val title: String, val note: String, val going: Boolean, val cover: Bitmap? = null, val share: () -> Float, val sign: String, val does: String, val turn: () -> Unit, val save: (() -> Unit)? = null, val open: (() -> Unit)? = null,
    val kind: Kind = Kind.PLAYS, val acts: List<Act> = emptyList(), val side: Act? = null) {
    enum class Kind { USES, PLAYS, LOADS, READS, SPEAKS }
    /** What is written and drawn of it, but for how far it is. */
    fun looks() = listOf(of, title, note, going, cover, sign, does, save != null, open != null, acts.map { it.name }, side?.name)
}

/** A round button with how far it is drawn around it. */
@SuppressLint("ViewConstructor")
class Ring(c: Context, private val large: Int = 16) : View(c) {
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = dp(2f); strokeCap = Paint.Cap.ROUND }
    private var icon: Icon? = null
    var colour = Look.ACCENT
        set(v) { if (field != v) { field = v; invalidate() } }
    var share = 0f
        set(v) { if (kotlin.math.abs(field - v) > .002f) { field = v; invalidate() } }
    init { background = c.press(null, dp(24f)) }
    fun sign(path: String) { icon = Icon(context, path, large, Look.TEXT, 2f, filled = path == Look.PLAY || path == Look.HALT); invalidate() }
    override fun onDraw(canvas: Canvas) {
        val x = width / 2f; val y = height / 2f; val r = dp(large.toFloat()); val i = dp(large / 2)
        line.color = 0x24FFFFFF
        canvas.drawCircle(x, y, r, line)
        line.color = colour
        if (share > 0f) canvas.drawArc(x - r, y - r, x + r, y + r, -90f, 360f * share.coerceAtMost(1f), false, line)
        icon?.let { it.setBounds((x - i).toInt(), (y - i).toInt(), (x + i).toInt(), (y + i).toInt()); it.draw(canvas) }
    }
}

/** The same above the bar, with room for more: a row for each thing that goes on, two at most. */
@SuppressLint("ViewConstructor")
class LiveCard(c: Context, behind: () -> Backdrop?, private val more: () -> Unit) : LinearLayout(c) {
    private var shown: List<Any?> = emptyList()
    private val rings = ArrayList<Pair<Ring, Live>>()

    init {
        orientation = VERTICAL; background = Pane(this, dp(20f), behind); clipToOutline = true; elevation = dp(12f); isClickable = true
        visibility = INVISIBLE; alpha = 0f; tag = false
    }

    override fun dispatchTouchEvent(e: android.view.MotionEvent) = finds(tag != false, e) && super.dispatchTouchEvent(e)

    fun fill(all: List<Live>) {
        val now = all.map { it.looks() }
        if (now != shown) {
            shown = now; rings.clear(); removeAllViews()
            for (l in all) addView(row(l), LayoutParams(-1, dp(64)))
            onGlass()
        } else for ((i, l) in all.withIndex()) rings[i] = rings[i].first to l
        tick()
    }
    fun tick() { for ((r, l) in rings) r.share = l.share().coerceAtLeast(0f) }

    private fun row(l: Live) = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL; setPadding(dp(8), 0, dp(8), 0)
        val b = l.cover
        if (b != null) addView(ImageView(context).apply { scaleType = ImageView.ScaleType.CENTER_CROP; background = round(Look.BG, dp(10f)); clipToOutline = true; setImageDrawable(BitmapDrawable(resources, b)); importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }, LayoutParams(dp(44), dp(44)).apply { marginStart = dp(4); marginEnd = dp(4) })
        val ring = Ring(context).apply { sign(l.sign); contentDescription = l.does; if (l.kind == Live.Kind.USES) colour = Look.WARN; setOnClickListener { l.turn() } }
        rings += ring to l
        addView(ring, dp(48), dp(48))
        addView(LinearLayout(context).apply {
            contentDescription = listOf(l.title, l.note, "More").filter { it.isNotEmpty() }.joinToString(", "); setOnClickListener { more() }
            orientation = VERTICAL; gravity = Gravity.CENTER_VERTICAL; setPadding(dp(8), 0, dp(4), 0)
            addView(context.text(l.title, 14f, Look.TEXT, 500))
            if (l.note.isNotEmpty()) addView(context.text(l.note, 12f, Look.MUTED).apply { setPadding(0, dp(4), 0, 0) })
        }, LayoutParams(0, -1, 1f))
        l.save?.let { addView(context.button("Download the video", Icon(context, Look.SAVE, 20, Look.SOFT), it), dp(48), dp(48)) }
        l.open?.let { addView(context.button(if (l.sign == Look.SAVE) "Show the downloads" else "Open the player", Icon(context, if (l.sign == Look.SAVE) Look.FORWARD else Look.FILL, 20, Look.SOFT), it), dp(48), dp(48)) }
    }
}

/** The card that the pill opens into: everything that goes on, with all its buttons. Filled anew when something of it changes. */
@SuppressLint("ViewConstructor")
class Deck(c: Context, private val menu: () -> Unit) : LinearLayout(c) {
    private var shown: List<Any?>? = null
    private val rings = ArrayList<Pair<Ring, Live>>()
    private val lines = ArrayList<Pair<Line, Live>>()
    init { orientation = VERTICAL; setPadding(0, dp(8), 0, dp(6)) }

    /** True when it was drawn anew. */
    fun fill(all: List<Live>): Boolean {
        val now = all.map { it.looks() }
        val anew = now != shown
        if (anew) {
            shown = now; rings.clear(); lines.clear(); removeAllViews()
            for (l in all) part(l)
            if (all.isEmpty()) addView(context.text("Nothing plays or loads right now", 14f, Look.MUTED).apply { setPadding(dp(18), dp(12), dp(18), dp(12)) })
            addView(View(context).apply { setBackgroundColor(Look.HAIR) }, LayoutParams(-1, dp(1)).apply { setMargins(dp(18), dp(6), dp(18), dp(4)) })
            addView(wide(Look.MORE, "Page menu", menu), LayoutParams(-1, dp(48)))
        } else { for ((i, r) in rings.withIndex()) rings[i] = r.first to (all.firstOrNull { it.of == r.second.of && it.kind == r.second.kind } ?: r.second); for ((i, r) in lines.withIndex()) lines[i] = r.first to (all.firstOrNull { it.of == r.second.of && it.kind == r.second.kind } ?: r.second) }
        tick()
        return anew
    }
    fun tick() { for ((r, l) in rings) r.share = l.share().coerceAtLeast(0f); for ((r, l) in lines) r.share = l.share() }

    private fun wide(icon: String, name: String, act: () -> Unit) = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL; setPadding(dp(18), 0, dp(18), 0); background = context.press(null, 0f); contentDescription = name; setOnClickListener { act() }
        addView(ImageView(context).apply { setImageDrawable(Icon(context, icon, 20, Look.SOFT)) }, LayoutParams(dp(20), dp(20)).apply { marginEnd = dp(14) })
        addView(context.text(name, 15f))
    }

    private fun part(l: Live) {
        val plays = l.kind == Live.Kind.PLAYS
        addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL; setPadding(dp(18), 0, dp(8), 0)
            val b = l.cover
            if (b != null) addView(ImageView(context).apply { scaleType = ImageView.ScaleType.CENTER_CROP; background = round(Look.BG, dp(12f)); clipToOutline = true; setImageDrawable(BitmapDrawable(resources, b)); importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }, LayoutParams(dp(56), dp(56)).apply { marginEnd = dp(14) })
            else if (!plays) addView(ImageView(context).apply { setImageDrawable(Icon(context, if (l.kind == Live.Kind.USES) (if (l.title.startsWith("Mic")) Look.VOICE else Look.CAMERA) else if (l.kind == Live.Kind.READS) Look.PAGE else if (l.kind == Live.Kind.SPEAKS) Look.GLOBE else Look.SAVE, 20, if (l.kind == Live.Kind.USES) Look.WARN else Look.SOFT)) }, LayoutParams(dp(20), dp(20)).apply { marginEnd = dp(14) })
            addView(LinearLayout(context).apply {
                orientation = VERTICAL; gravity = Gravity.CENTER_VERTICAL
                addView(context.text(l.title, 15f, Look.TEXT, 500))
                if (l.note.isNotEmpty()) addView(context.text(l.note, 13f, Look.MUTED).apply { setPadding(0, dp(4), 0, 0) })
            }, LayoutParams(0, -1, 1f))
            // A word says it better than a sign where something ends or changes for good.
            if (l.kind == Live.Kind.USES || l.kind == Live.Kind.SPEAKS) addView(context.text(l.does.substringBefore(" the"), 14f, if (l.kind == Live.Kind.USES) Look.WARN else Look.ACCENT, 600).apply { gravity = Gravity.CENTER; setPadding(dp(18), 0, dp(18), 0); contentDescription = l.does; background = context.press(round(0x14FFFFFF, dp(20f)), dp(20f)); setOnClickListener { l.turn() } }, LayoutParams(-2, dp(44)).apply { marginEnd = dp(10) })
            if (!plays) { l.open?.let { addView(context.button("Show the downloads", Icon(context, Look.FORWARD, 20, Look.SOFT), it), dp(48), dp(48)) } }
        }, LayoutParams(-1, dp(72)))
        if (plays) addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER
            val ring = Ring(context, 24).apply { sign(l.sign); contentDescription = l.does; setOnClickListener { l.turn() } }
            rings += ring to l
            fun act(a: Act) = addView(context.button(a.name, Icon(context, a.sign, 22, Look.TEXT), a.run), LayoutParams(dp(52), dp(56)))
            l.acts.filter { it.sign == Look.PREVIOUS || it.sign == Look.BACK10 }.forEach(::act)
            addView(ring, LayoutParams(dp(68), dp(60)))
            l.acts.filter { it.sign == Look.ON10 || it.sign == Look.NEXT }.forEach(::act)
            l.save?.let { act(Act(Look.SAVE, "Download the video", it)) }
            l.open?.let { act(Act(Look.FILL, "Open the player", it)) }
        }, LayoutParams(-1, dp(64)))
        else if (l.kind != Live.Kind.USES && l.kind != Live.Kind.SPEAKS) { val line = Line(context); lines += line to l; addView(line, LayoutParams(-1, dp(3)).apply { setMargins(dp(18), 0, dp(18), dp(10)) }) }
    }

    private class Line(c: Context) : View(c) {
        private val p = Paint(Paint.ANTI_ALIAS_FLAG)
        var share = 0f; set(v) { if (kotlin.math.abs(field - v) > .002f) { field = v; invalidate() } }
        override fun onDraw(canvas: Canvas) {
            val r = height / 2f
            p.color = 0x1AFFFFFF; canvas.drawRoundRect(0f, 0f, width.toFloat(), height.toFloat(), r, r, p)
            if (share > 0f) { p.color = Look.ACCENT; canvas.drawRoundRect(0f, 0f, (width * share.coerceAtMost(1f)).coerceAtLeast(height.toFloat()), height.toFloat(), r, r, p) }
        }
    }
}

/** What floats over a page has a hair of light around it, or it would be lost on a dark one. */
fun View.floating(radius: Float, colour: Int = Look.SURFACE) = round(colour, radius).apply { setStroke(maxOf(1, dp(.7f).toInt()), EDGE) }
const val EDGE = 0x1FFFFFFF
