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
class Home(c: Context, private val pick: (Tab) -> Unit) : FrameLayout(c) {
    private val hello = c.text("", 15f, Look.MUTED)
    private val clock = c.text("", 76f, Look.STRONG).apply { letterSpacing = -.04f }
    private val day = c.text("", 15f, Look.MUTED)
    private val hint = c.text("Your open tabs, drawn as a trail. Tap a star to jump back to it.", 13f, Look.MUTED, oneLine = false)
    private val stars = Stars(c)
    private val tick = object : Runnable { override fun run() { time(); postDelayed(this, 60_000 - System.currentTimeMillis() % 60_000) } }

    init {
        addView(Sky(c, 120, 21, floatArrayOf(.68f, .07f, .29f)), LayoutParams(-1, -1))
        val words = android.widget.LinearLayout(c).apply { orientation = android.widget.LinearLayout.VERTICAL }
        words.addView(hello)
        words.addView(clock, android.widget.LinearLayout.LayoutParams(-2, -2).apply { topMargin = -dp(6); bottomMargin = -dp(4); leftMargin = -dp(3) })
        words.addView(day)
        words.addView(hint, android.widget.LinearLayout.LayoutParams(dp(250), -2).apply { topMargin = dp(22) })
        addView(words, LayoutParams(-2, -2).apply { leftMargin = dp(24); topMargin = dp(72) })
        addView(stars, LayoutParams(-1, -1).apply { topMargin = dp(290); bottomMargin = dp(112) })
    }

    override fun onAttachedToWindow() { super.onAttachedToWindow(); tick.run() }
    override fun onDetachedFromWindow() { removeCallbacks(tick); super.onDetachedFromWindow() }

    private fun time() {
        val now = Calendar.getInstance()
        hello.text = when (now.get(Calendar.HOUR_OF_DAY)) { in 5..11 -> "Good morning"; in 12..17 -> "Good afternoon"; else -> "Good evening" }
        clock.text = DateFormat.format(if (DateFormat.is24HourFormat(context)) "H:mm" else "h:mm", now)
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
        hint.visibility = if (all.size > 1 && !sitting) VISIBLE else GONE
        stars.fill(some, active)
    }

    @SuppressLint("ViewConstructor")
    private inner class Stars(c: Context) : ViewGroup(c) {
        private var tabs = emptyList<Tab>()
        private var active: Tab? = null
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val star = c.star(20)

        init { setWillNotDraw(false) }

        fun fill(some: List<Tab>, now: Tab) {
            tabs = some; active = now
            removeAllViews()
            for (t in some) addView(context.text(t.name, 13f, if (t === now) Look.TEXT else Look.MUTED).apply {
                setPadding(dp(if (t === now) 46 else 40), 0, dp(8), 0)
                background = context.press(null, dp(24f))
                contentDescription = if (t === now) "${t.name}, open now" else t.name
                setOnClickListener { pick(t) }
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
            paint.style = Paint.Style.STROKE; paint.strokeWidth = dp(1f); paint.color = 0x2EFFFFFF
            for (i in 1 until tabs.size) {
                val from = tabs.indexOfFirst { it.id == tabs[i].parent }.let { if (it in 0 until i) it else i - 1 }
                canvas.drawLine(x(from), y(from), x(i), y(i), paint)
            }
            for (i in tabs.indices) {
                paint.style = Paint.Style.FILL
                if (tabs[i] === active) {
                    paint.color = Look.BG; canvas.drawCircle(x(i), y(i), dp(14f), paint)
                    paint.style = Paint.Style.STROKE; paint.color = 0x735AD0F0; canvas.drawCircle(x(i), y(i), dp(14f), paint)
                    val s = dp(10); star.setBounds(x(i).toInt() - s, y(i).toInt() - s, x(i).toInt() + s, y(i).toInt() + s); star.draw(canvas)
                } else { paint.color = 0xEBFFFFFF.toInt(); canvas.drawCircle(x(i), y(i), dp(SIZE[i % SIZE.size]), paint) }
            }
        }
    }

    private companion object {
        val ACROSS = floatArrayOf(.3f, .54f, .2f, .46f, .14f, .38f, .58f, .24f, .5f, .16f)
        val SIZE = floatArrayOf(3f, 3.6f, 3f, 3.3f, 2.8f, 3f)
    }
}
