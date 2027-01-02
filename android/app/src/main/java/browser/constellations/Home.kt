package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.text.format.DateFormat
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import java.util.Calendar
import java.util.Date
import kotlin.math.max

/** The new tab page: sky, clock and the open tabs as a constellation. */
@SuppressLint("ViewConstructor")
class Home(c: Context, settings: () -> Unit, private val pick: (Tab) -> Unit) : FrameLayout(c) {
    private val hello = c.text("", 15f, Look.MUTED)
    private val clock = c.text("", 76f, Look.STRONG).apply { letterSpacing = -.04f }
    private val day = c.text("", 15f, Look.MUTED)
    private val hint = c.text("Your open tabs, drawn as a trail. Tap a star to jump back to it.", 13f, Look.MUTED, oneLine = false)
    private val stars = Stars(c)
    private val tick = object : Runnable { override fun run() { time(); postDelayed(this, 60_000 - System.currentTimeMillis() % 60_000) } }

    init {
        val wall = if (Look.private) null else Wallpaper.load(c)
        if (wall != null) {
            addView(android.widget.ImageView(c).apply { setImageBitmap(wall); scaleType = android.widget.ImageView.ScaleType.CENTER_CROP; importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }, LayoutParams(-1, -1))
            addView(View(c).apply { setBackgroundColor((Prefs.wallpaperDim * 255 / 100) shl 24) }, LayoutParams(-1, -1))
        } else addView(Sky(c, 120, 21, floatArrayOf(.68f, .07f, .29f), Look.private), LayoutParams(-1, -1))
        val words = android.widget.LinearLayout(c).apply { orientation = android.widget.LinearLayout.VERTICAL }
if (Look.private) {
            words.addView(android.widget.ImageView(c).apply { setImageDrawable(Icon(c, Look.MOON, 22, Look.ACCENT)) }, android.widget.LinearLayout.LayoutParams(dp(24), dp(24)))
            words.addView(c.text("Private voyage", 34f, Look.STRONG, 600).apply { letterSpacing = -.02f }, android.widget.LinearLayout.LayoutParams(-2, -2).apply { topMargin = dp(30) })
            words.addView(c.text("These tabs leave no trail behind. Nothing you open here is kept once you close them.", 15f, Look.MUTED, oneLine = false), android.widget.LinearLayout.LayoutParams(-2, -2).apply { topMargin = dp(14); rightMargin = dp(24) })
            for ((i, line) in listOf("History is not saved", "Cookies and site data are cleared on close", "Shields stay on").withIndex()) words.addView(c.text(line, 15f, Look.SOFT).apply {
                compoundDrawablePadding = dp(12); setCompoundDrawablesWithIntrinsicBounds(Icon(c, "M7 12a5 5 0 1 0 10 0a5 5 0 1 0-10 0", 14, Look.ACCENT, 2f), null, null, null)
            }, android.widget.LinearLayout.LayoutParams(-2, dp(34)).apply { if (i == 0) topMargin = dp(18) })
        } else {
            words.addView(hello)
            words.addView(clock, android.widget.LinearLayout.LayoutParams(-2, -2).apply { topMargin = -dp(6); bottomMargin = -dp(4); leftMargin = -dp(3) })
            words.addView(day)
            words.addView(hint, android.widget.LinearLayout.LayoutParams(dp(250), -2).apply { topMargin = dp(22) })
        }
        addView(words, LayoutParams(-2, -2).apply { leftMargin = dp(24); topMargin = dp(72) })
        addView(stars, LayoutParams(-1, -1).apply { topMargin = dp(if (Look.private) 360 else 290); bottomMargin = dp(112) })
        if (!Look.private) addView(c.button("Settings", Icon(c, Look.TUNE, 20, Look.SOFT), settings), LayoutParams(dp(48), dp(48), Gravity.END or Gravity.TOP).apply { topMargin = dp(56); rightMargin = dp(12) })
    }

    override fun onAttachedToWindow() { super.onAttachedToWindow(); tick.run() }
    override fun onDetachedFromWindow() { removeCallbacks(tick); super.onDetachedFromWindow() }

    private fun time() {
        val now = Calendar.getInstance()
        hello.text = greeting(now)
        hello.visibility = if (Prefs.showGreeting) VISIBLE else GONE
        clock.visibility = if (Prefs.showClock) VISIBLE else GONE; day.visibility = clock.visibility
        val long = when (Prefs.clock) { "24-hour" -> true; "12-hour" -> false; else -> DateFormat.is24HourFormat(context) }
        clock.text = DateFormat.format(if (long) "H:mm" else "h:mm", now)
        day.text = java.text.SimpleDateFormat("EEEE, d MMMM", java.util.Locale.ENGLISH).format(Date())
    }

    /** `active`: the star that is lit. `coming`: a new tab that is not in the trail yet. */
    fun fill(tabs: Tabs, active: Tab = tabs.active, coming: Tab? = null) {
        time()
        val sitting = resources.configuration.screenHeightDp < 560
        stars.visibility = if (sitting) INVISIBLE else VISIBLE
        val all = tabs.tree().map { it.first } + listOfNotNull(coming)
        // As many as there is room for; the rest are in the trail.
        val some = if (all.size <= 10) all else all.sortedByDescending { if (it === active) Long.MAX_VALUE else it.used }.take(10).toSet().let { s -> all.filter { it in s } }
        hint.visibility = if (all.size > 1 && !sitting && Prefs.trailHint) VISIBLE else GONE
        stars.fill(some, active)
    }

    @SuppressLint("ViewConstructor")
    private inner class Stars(c: Context) : ViewGroup(c) {
        private var tabs = emptyList<Tab>()
        private var active: Tab? = null
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val star = Icon(c, Look.STAR, 20, Look.ACCENT, filled = !Look.private)
        private val dashes = android.graphics.DashPathEffect(floatArrayOf(c.dp(4f), c.dp(5f)), 0f)

        init { setWillNotDraw(false) }

        fun fill(some: List<Tab>, now: Tab) {
            tabs = some; active = now
            removeAllViews()
            for (t in some) addView(context.text(if (t.id < 0) "" else t.name, 13f, if (t === now) Look.TEXT else Look.MUTED).apply {
                setPadding(dp(if (t === now) 46 else 40), 0, dp(8), 0)
                background = context.press(null, dp(24f))
                contentDescription = if (t === now) "${t.name}, open now" else t.name
                if (t.id < 0) importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO else setOnClickListener { pick(t) }
            })
            requestLayout(); invalidate()
        }

        private fun x(i: Int) = width * ACROSS[i % ACROSS.size]
        /** Rows are never closer than a finger needs. */
        private fun y(i: Int): Float { val n = max(tabs.size, 6); val h = height - dp(48f); return dp(24f) + h * (i + (n - tabs.size) / 3f) / (n - 1) }

        override fun onMeasure(w: Int, h: Int) {
            super.onMeasure(w, h)
            for (i in 0 until childCount) getChildAt(i).measure(MeasureSpec.makeMeasureSpec((measuredWidth * (1 - ACROSS[i % ACROSS.size])).toInt() + dp(16), MeasureSpec.AT_MOST), MeasureSpec.makeMeasureSpec(dp(48), MeasureSpec.EXACTLY))
        }

        override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
            for (i in 0 until childCount) getChildAt(i).let { val a = (x(i) - dp(24f)).toInt(); val o = (y(i) - dp(24f)).toInt(); it.layout(a, o, a + it.measuredWidth, o + dp(48)) }
        }

        override fun onDraw(canvas: Canvas) {
            paint.style = Paint.Style.STROKE; paint.strokeWidth = dp(1f); paint.color = 0x2EFFFFFF; paint.pathEffect = if (Look.private) dashes else null
            val trail = tabs.indices.filter { tabs[it].pin == null }
            // A pinned tab is a star of its own: only what was opened from it, or it from, is joined to it (G5).
            for (p in tabs.indices - trail.toSet()) for (i in trail) if (tabs[i].parent == tabs[p].id || tabs[p].parent == tabs[i].id) canvas.drawLine(x(p), y(p), x(i), y(i), paint)
            for ((n, i) in trail.withIndex()) {
                if (n == 0) continue
                val from = trail.take(n).find { tabs[it].id == tabs[i].parent } ?: trail[n - 1]
                // One that a computer sent hangs on a dashed line until it is answered.
                if (tabs[i].id < 0) { paint.color = Look.accent(0x66); paint.pathEffect = dashes }
                canvas.drawLine(x(from), y(from), x(i), y(i), paint)
            }
            paint.pathEffect = null
            for (i in tabs.indices) {
                paint.style = Paint.Style.FILL
                if (tabs[i].pin != null && tabs[i] !== active) {
                    paint.color = Look.BG; canvas.drawCircle(x(i), y(i), dp(12f), paint)
                    Signs.draw(canvas, context, tabs[i], x(i), y(i), dp(20f), Look.SOFT, if (tabs[i].session == null) .45f else 1f)
                } else if (tabs[i] === active) {
                    paint.color = Look.BG; canvas.drawCircle(x(i), y(i), dp(14f), paint)
                    paint.style = Paint.Style.STROKE; paint.color = Look.accent(0x73); canvas.drawCircle(x(i), y(i), dp(14f), paint)
                    val s = dp(10); star.setBounds(x(i).toInt() - s, y(i).toInt() - s, x(i).toInt() + s, y(i).toInt() + s); star.draw(canvas)
                } else if (tabs[i].id < 0) {
                    paint.color = Look.BG; canvas.drawCircle(x(i), y(i), dp(11f), paint); paint.color = Look.ACCENT; canvas.drawCircle(x(i), y(i), dp(4f), paint)
                    paint.style = Paint.Style.STROKE; paint.color = Look.accent(0x80); canvas.drawCircle(x(i), y(i), dp(11f), paint)
                } else if (Look.private) { paint.color = Look.BG; canvas.drawCircle(x(i), y(i), dp(5f), paint); paint.style = Paint.Style.STROKE; paint.color = Look.MUTED; canvas.drawCircle(x(i), y(i), dp(4f), paint) } else { paint.color = Look.STAR_LIGHT and 0xFFFFFF or (0xEB shl 24); canvas.drawCircle(x(i), y(i), dp(SIZE[i % SIZE.size]), paint) }
            }
        }
    }

    private companion object {
        val ACROSS = floatArrayOf(.3f, .54f, .2f, .46f, .14f, .38f, .58f, .24f, .5f, .16f)
        val SIZE = floatArrayOf(3f, 3.6f, 3f, 3.3f, 2.8f, 3f)
    }
}

/** The owner's own picture behind the new tab. */
object Wallpaper {
    private fun file(c: Context) = java.io.File(c.filesDir, "wallpaper")
    fun has(c: Context) = file(c).exists()
    fun load(c: Context): android.graphics.Bitmap? = if (has(c)) runCatching { android.graphics.BitmapFactory.decodeFile(file(c).path) }.getOrNull() else null
    fun clear(c: Context) { file(c).delete() }
    /** Kept no larger than the screen needs, and without what the file says about where it was taken. */
    fun set(c: Context, from: android.net.Uri): Boolean = runCatching {
        val most = maxOf(c.resources.displayMetrics.widthPixels, c.resources.displayMetrics.heightPixels)
        val b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(c.contentResolver, from)) { d, i, _ ->
            val share = most.toFloat() / maxOf(i.size.width, i.size.height)
            if (share < 1) d.setTargetSize((i.size.width * share).toInt().coerceAtLeast(1), (i.size.height * share).toInt().coerceAtLeast(1))
            d.allocator = android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE
        }
        file(c).outputStream().use { b.compress(android.graphics.Bitmap.CompressFormat.JPEG, 90, it) }
    }.getOrDefault(false)
}

fun greeting(now: Calendar = Calendar.getInstance()) = when (now.get(Calendar.HOUR_OF_DAY)) { in 5..11 -> "Good morning"; in 12..17 -> "Good afternoon"; else -> "Good evening" } + if (Prefs.greetingName.isBlank()) "" else ", ${Prefs.greetingName.trim()}"
