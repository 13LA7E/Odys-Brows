package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.view.Gravity
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import java.util.Random

/** Small stars that stand still. `clear`: a part (right, top, bottom, from 0 to 1) where text stands. */
@SuppressLint("ViewConstructor")
class Sky(c: Context, n: Int, seed: Long, private val clear: FloatArray? = null) : View(c) {
    private val stars = Random(seed).let { r -> List(n) { floatArrayOf(r.nextFloat(), r.nextFloat(), SIZES[r.nextInt(6)], LIGHTS[r.nextInt(5)]) } }
        .filter { s -> clear == null || !(s[0] < clear[0] && s[1] > clear[1] && s[1] < clear[2]) }
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = -1 }
    override fun onDraw(canvas: Canvas) { for (s in stars) { paint.alpha = (s[3] * 255).toInt(); canvas.drawCircle(s[0] * width, s[1] * height, dp(s[2]), paint) } }
    private companion object { val SIZES = floatArrayOf(.6f, .7f, .8f, .9f, 1.1f, 1.3f); val LIGHTS = floatArrayOf(.25f, .35f, .45f, .55f, .7f) }
}

/** The trail, pulled up from the bar. */
@SuppressLint("ViewConstructor")
class Trail(c: Context, private val on: Actions) : FrameLayout(c) {
    interface Actions {
        fun pick(tab: Tab)
        fun shut(tab: Tab)
        fun fresh()
        fun relight(closed: Closed)
        /** 0 closed, 1 open. */
        fun opened(share: Float)
    }

    private val list = LinearLayout(c).apply { orientation = LinearLayout.VERTICAL; setPadding(dp(8), dp(4), dp(8), 0) }
    private val scroll = ScrollView(c).apply { isVerticalScrollBarEnabled = false; clipToPadding = false; addView(list) }
    private val slop = ViewConfiguration.get(c).scaledTouchSlop
    var isOpen = false
        private set
    private var share = 0f

    init {
        background = android.graphics.drawable.GradientDrawable().apply { setColor(Look.BG); cornerRadii = floatArrayOf(dp(20f), dp(20f), dp(20f), dp(20f), 0f, 0f, 0f, 0f) }
        clipToOutline = true
        elevation = dp(8f)
        addView(Sky(c, 34, 9), LayoutParams(-1, -1))
        addView(View(c).apply { background = round(0x47FFFFFF, dp(2f)) }, LayoutParams(dp(36), dp(4), Gravity.CENTER_HORIZONTAL or Gravity.TOP).apply { topMargin = dp(10) })
        addView(scroll, LayoutParams(-1, -1).apply { topMargin = dp(24) })
        isClickable = true
        visibility = INVISIBLE
        contentDescription = "Trail"
        accessibilityPaneTitle = "Trail"
    }

    fun room(below: Int) = scroll.setPadding(0, 0, 0, below)

    fun fill(tabs: Tabs) {
        list.removeAllViews()
        val tree = tabs.tree().map { it.first to it.second.coerceAtMost(3) }
        tree.forEachIndexed { i, (tab, level) ->
            val on = tab === tabs.active
            val rest = tree.subList(i + 1, tree.size)
            // Does the line at `k` go on below this row? At 0 always: the new tab is at its end.
            val through = BooleanArray(level) { k -> k == 0 || rest.takeWhile { it.second > k }.any { it.second == k + 1 } }
            val row = Row(level, i == 0, through, level == 0 || rest.firstOrNull()?.second == level + 1, on)
            row.add(context.text(tab.name, 15f, if (on) Look.TEXT else Look.SOFT), tab.name) { this.on.pick(tab) }
            val x = context.button("Close ${tab.name}", Icon(context, Look.CLOSE, 18, if (on) Look.SOFT else Look.NODE)) { this.on.shut(tab) }
            row.addView(x, dp(48), dp(48))
            list.addView(row, -1, dp(48))
        }
        Row(0, false, BooleanArray(0), down = false, active = false, node = 2).also { r -> r.add(context.text("New tab", 15f, Look.MUTED), "New tab") { on.fresh() }; list.addView(r, -1, dp(48)) }
        if (tabs.closed.isNotEmpty()) {
            list.addView(context.text("Closed earlier", 12.5f, Look.MUTED).apply { setPadding(dp(46), dp(12), 0, 0) }, -1, dp(36))
            tabs.closed.take(12).forEachIndexed { i, gone ->
                val r = Row(0, i == 0, BooleanArray(0), i < minOf(tabs.closed.size, 12) - 1, false, node = if (i == 0) 3 else 4)
                r.add(context.text(gone.title, 15f, Look.CLOSED), "Relight ${gone.title}") { on.relight(gone) }
                r.addView(context.text("Relight", 13.5f, Look.ACCENT).apply { setPadding(dp(14), 0, dp(14), 0); setOnClickListener { on.relight(gone) }; importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }, -2, dp(48))
                list.addView(r, -1, dp(48))
            }
        }
    }

    /** `node`: 0 a tab, 2 new tab, 3 and 4 closed ones. Rows draw their own piece of the lines. */
    @SuppressLint("ViewConstructor")
    private inner class Row(val level: Int, val first: Boolean, val through: BooleanArray, val down: Boolean, val active: Boolean, val node: Int = 0) : LinearLayout(context) {
        private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x29FFFFFF; style = Paint.Style.STROKE; strokeWidth = dp(1f); if (node > 2) { color = 0x1FFFFFFF; pathEffect = DashPathEffect(floatArrayOf(dp(2f), dp(5f)), 0f) } }
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
        private val star = if (node == 2) Icon(context, Look.PLUS, 11, Look.MUTED, 2.4f) else context.star(16)
        private val bend = Path()
        private val dashes = DashPathEffect(floatArrayOf(dp(3f), dp(3f)), 0f)

        init {
            gravity = Gravity.CENTER_VERTICAL
            setWillNotDraw(false)
            background = context.press(if (active) round(0x12FFFFFF, dp(8f)) else null, dp(8f))
        }

        fun add(t: android.widget.TextView, name: String, act: () -> Unit) {
            t.setPadding(dp(46 + 20 * level), 0, 0, 0)
            t.contentDescription = if (active) "$name, open now" else name
            t.setOnClickListener { act() }
            addView(t, LayoutParams(0, dp(48), 1f))
        }

        private fun x(level: Int) = dp(20f + 20f * level)

        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            val mid = height / 2f; val h = height.toFloat()
            for (k in 0 until level) if (through[k]) canvas.drawLine(x(k), 0f, x(k), h, line)
            if (level > 0) {
                bend.reset(); bend.moveTo(x(level - 1), 0f); bend.lineTo(x(level - 1), mid - dp(8f)); bend.quadTo(x(level - 1), mid, x(level - 1) + dp(8f), mid); bend.lineTo(x(level), mid)
                canvas.drawPath(bend, line)
            } else if (!first) canvas.drawLine(x(0), 0f, x(0), mid, line)
            if (down) canvas.drawLine(x(level), mid, x(level), h, line)
            val cx = x(level)
            fill.style = Paint.Style.FILL
            when {
                node > 2 -> { fill.color = Look.BG; canvas.drawCircle(cx, mid, dp(5f), fill); fill.color = if (node == 3) 0x66FFFFFF else 0x33FFFFFF; canvas.drawCircle(cx, mid, dp(3.5f), fill) }
                active || node == 2 -> {
                    val r = dp(if (active) 12f else 10f)
                    fill.color = Look.BG; canvas.drawCircle(cx, mid, r, fill)
                    fill.style = Paint.Style.STROKE; fill.strokeWidth = dp(1f)
                    fill.color = if (active) 0x665AD0F0 else 0x47FFFFFF
                    fill.pathEffect = if (active) null else dashes
                    canvas.drawCircle(cx, mid, r - dp(.5f), fill)
                    fill.pathEffect = null
                    val s = star.intrinsicWidth / 2
                    star.setBounds((cx - s).toInt(), (mid - s).toInt(), (cx + s).toInt(), (mid + s).toInt()); star.draw(canvas)
                }
                else -> { fill.color = Look.BG; canvas.drawCircle(cx, mid, dp(6f), fill); fill.color = Look.NODE; canvas.drawCircle(cx, mid, dp(3.5f), fill) }
            }
        }
    }

    /** Follows the finger. */
    fun at(s: Float) {
        animate().cancel()
        share = s.coerceIn(0f, 1f)
        if (visibility != VISIBLE) visibility = VISIBLE
        translationY = (1 - share) * height
        on.opened(share)
    }

    fun settle(open: Boolean) {
        isOpen = open
        if (height == 0) { post { settle(open) }; return }
        if (visibility != VISIBLE) { if (!open) { on.opened(0f); return }; translationY = height.toFloat(); visibility = VISIBLE }
        animate().translationY(if (open) 0f else height.toFloat()).setDuration(Look.QUIET).setUpdateListener { share = 1 - translationY / height; on.opened(share) }
            .withEndAction { on.opened(if (open) 1f else 0f); if (!open) visibility = INVISIBLE }.start()
    }

    fun toActive(tabs: Tabs) { val i = tabs.tree().indexOfFirst { it.first === tabs.active }; scroll.post { scroll.scrollTo(0, (i * dp(48) - scroll.height / 3).coerceAtLeast(0)) } }

    // Pulling down: from the handle, or from the list when it is at its top.
    private var y0 = 0f
    private var pulling = false
    private var speed: VelocityTracker? = null

    override fun onInterceptTouchEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_DOWN) { y0 = e.rawY; pulling = false; speed?.recycle(); speed = VelocityTracker.obtain() }
        if (e.actionMasked == MotionEvent.ACTION_MOVE && e.rawY - y0 > slop && (scroll.scrollY == 0)) { pulling = true; return true }
        return e.y < dp(24f)
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        val c = MotionEvent.obtain(e); c.setLocation(e.rawX, e.rawY); speed?.addMovement(c); c.recycle()
        when (e.actionMasked) {
            MotionEvent.ACTION_MOVE -> { pulling = true; at(1 - (e.rawY - y0).coerceAtLeast(0f) / height) }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> if (pulling) {
                speed?.computeCurrentVelocity(1000)
                val v = speed?.yVelocity ?: 0f
                settle(if (v > dp(500f)) false else if (v < -dp(500f)) true else share > .7f)
                pulling = false
            }
        }
        return true
    }
}
