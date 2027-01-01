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

/** One thing that goes on right now: what plays, or what is being downloaded. `share` from 0 to 1, below 0 when nobody knows. */
class Live(val of: Any, val title: String, val note: String, val going: Boolean, val cover: Bitmap? = null, val share: () -> Float, val sign: String, val does: String, val turn: () -> Unit, val save: (() -> Unit)? = null, val open: (() -> Unit)? = null) {
    /** What is written and drawn of it, but for how far it is. */
    fun looks() = listOf(of, title, note, going, cover, sign, does, save != null, open != null)
}

/** A round button with how far it is drawn around it. */
@SuppressLint("ViewConstructor")
class Ring(c: Context) : View(c) {
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = dp(2f); strokeCap = Paint.Cap.ROUND }
    private var icon: Icon? = null
    var share = 0f
        set(v) { if (kotlin.math.abs(field - v) > .002f) { field = v; invalidate() } }
    init { background = c.press(null, dp(24f)) }
    fun sign(path: String) { icon = Icon(context, path, 16, Look.TEXT, 2f, filled = path == Look.PLAY); invalidate() }
    override fun onDraw(canvas: Canvas) {
        val x = width / 2f; val y = height / 2f; val r = dp(16f); val i = dp(8)
        line.color = 0x24FFFFFF
        canvas.drawCircle(x, y, r, line)
        line.color = Look.ACCENT
        if (share > 0f) canvas.drawArc(x - r, y - r, x + r, y + r, -90f, 360f * share.coerceAtMost(1f), false, line)
        icon?.let { it.setBounds((x - i).toInt(), (y - i).toInt(), (x + i).toInt(), (y + i).toInt()); it.draw(canvas) }
    }
}

/** The same above the bar, with room for more: a row for each thing that goes on, two at most. */
@SuppressLint("ViewConstructor")
class LiveCard(c: Context) : LinearLayout(c) {
    private var shown: List<Any?> = emptyList()
    private val rings = ArrayList<Pair<Ring, Live>>()

    init {
        orientation = VERTICAL; background = floating(dp(20f)); clipToOutline = true; elevation = dp(12f); isClickable = true
        visibility = INVISIBLE; alpha = 0f; tag = false
    }

    fun fill(all: List<Live>) {
        val now = all.map { it.looks() }
        if (now != shown) {
            shown = now; rings.clear(); removeAllViews()
            for (l in all) addView(row(l), LayoutParams(-1, dp(64)))
        } else for ((i, l) in all.withIndex()) rings[i] = rings[i].first to l
        tick()
    }
    fun tick() { for ((r, l) in rings) r.share = l.share().coerceAtLeast(0f) }

    private fun row(l: Live) = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL; setPadding(dp(8), 0, dp(8), 0)
        val b = l.cover
        if (b != null) addView(ImageView(context).apply { scaleType = ImageView.ScaleType.CENTER_CROP; background = round(Look.BG, dp(10f)); clipToOutline = true; setImageDrawable(BitmapDrawable(resources, b)); importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }, LayoutParams(dp(44), dp(44)).apply { marginStart = dp(4); marginEnd = dp(4) })
        val ring = Ring(context).apply { sign(l.sign); contentDescription = l.does; setOnClickListener { l.turn() } }
        rings += ring to l
        addView(ring, dp(48), dp(48))
        addView(LinearLayout(context).apply {
            orientation = VERTICAL; gravity = Gravity.CENTER_VERTICAL; setPadding(dp(8), 0, dp(4), 0)
            addView(context.text(l.title, 14f, Look.TEXT, 500))
            if (l.note.isNotEmpty()) addView(context.text(l.note, 12f, Look.MUTED).apply { setPadding(0, dp(4), 0, 0) })
        }, LayoutParams(0, -1, 1f))
        l.save?.let { addView(context.button("Download the video", Icon(context, Look.SAVE, 20, Look.SOFT), it), dp(48), dp(48)) }
        l.open?.let { addView(context.button(if (l.sign == Look.SAVE) "Show the downloads" else "Open the player", Icon(context, if (l.sign == Look.SAVE) Look.FORWARD else Look.FILL, 20, Look.SOFT), it), dp(48), dp(48)) }
    }
}

/** What floats over a page has a hair of light around it, or it would be lost on a dark one. */
fun View.floating(radius: Float, colour: Int = Look.SURFACE) = round(colour, radius).apply { setStroke(maxOf(1, dp(.7f).toInt()), EDGE) }
const val EDGE = 0x1FFFFFFF
