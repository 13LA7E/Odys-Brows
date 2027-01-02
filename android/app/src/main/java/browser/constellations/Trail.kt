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
class Sky(c: Context, n: Int, seed: Long, private val clear: FloatArray? = null, private val hollow: Boolean = false) : View(c) {
    private val stars = Random(seed).let { r -> List(n) { floatArrayOf(r.nextFloat(), r.nextFloat(), SIZES[r.nextInt(6)], LIGHTS[r.nextInt(5)]) } }
        .filter { s -> clear == null || !(s[0] < clear[0] && s[1] > clear[1] && s[1] < clear[2]) }
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Look.STAR_LIGHT; if (hollow) { style = Paint.Style.STROKE; strokeWidth = dp(.8f) } }
    private val off = Prefs.stars == "Off"
    private val drift = Prefs.stars == "Drifting" && n > 100 && Motion.on
    override fun onDraw(canvas: Canvas) {
        if (off) return
        // A slow walk of the whole sky; it stands still while nothing is looked at.
        val way = if (drift) (android.os.SystemClock.uptimeMillis() % LAP) / LAP.toFloat() else 0f
        for (s in stars) {
            paint.alpha = (s[3] * 255).toInt()
            val x = (s[0] + way * (if (s[2] > .85f) 2 else 1)) % 1f
            canvas.drawCircle(x * width, s[1] * height, dp(if (hollow && s[2] > 1f) 2.6f else s[2]), paint)
        }
        if (drift && isShown) postInvalidateDelayed(50)
    }
    private companion object { const val LAP = 600_000L; val SIZES = floatArrayOf(.6f, .7f, .8f, .9f, 1.1f, 1.3f); val LIGHTS = floatArrayOf(.25f, .35f, .45f, .55f, .7f) }
}

private class Dot(c: Context, color: Int) : android.graphics.drawable.Drawable() {
    private val size = c.dp(6)
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color }
    override fun draw(canvas: Canvas) = canvas.drawCircle(bounds.exactCenterX(), bounds.exactCenterY(), size / 2f, paint)
    override fun getIntrinsicWidth() = size
    override fun getIntrinsicHeight() = size
    override fun setAlpha(a: Int) { paint.alpha = a }
    override fun setColorFilter(f: android.graphics.ColorFilter?) { paint.colorFilter = f }
    @Deprecated("Deprecated in Java") override fun getOpacity() = android.graphics.PixelFormat.TRANSLUCENT
}

/** The trail, pulled up from the bar. */
@SuppressLint("ViewConstructor")
class Trail(c: Context, private val on: Actions) : FrameLayout(c) {
    interface Actions {
        fun pick(tab: Tab)
        fun shut(tab: Tab)
        fun fresh()
        fun relight(closed: Closed)
        /** Takes closed tabs off the list for good. */
        fun forget(closed: List<Closed>)
        fun shutAll()
        /** The menu of a tab that is held. */
        fun held(tab: Tab)
        fun space(space: Int)
        fun settings()
        /** What is open on a computer (M-03b). */
        fun onComputer(id: String)
        fun mute(tab: Tab)
        /** A free star was put elsewhere. */
        fun placed()
        /** 0 closed, 1 open. */
        fun opened(share: Float)
    }

    private val list = object : LinearLayout(c) { override fun dispatchDraw(canvas: Canvas) { lines(canvas); super.dispatchDraw(canvas) } }.apply { orientation = LinearLayout.VERTICAL; setPadding(dp(8), dp(4), dp(8), 0) }
    private val heads = LinearLayout(c).apply { gravity = Gravity.CENTER_VERTICAL; setPadding(dp(8), 0, dp(4), 0) }
    private val scroll = ScrollView(c).apply { slimBar(); clipToPadding = false; addView(list) }
    private val slop = ViewConfiguration.get(c).scaledTouchSlop
    var isOpen = false
        private set
    private val spring = Spring { y -> translationY = y; on.opened(1 - y / height.coerceAtLeast(1)) }
    private var shown = emptyList<Any>()
    private var touched = false
    private var later: (() -> Unit)? = null

    init {
        background = android.graphics.drawable.GradientDrawable().apply { setColor(Look.BG); cornerRadii = floatArrayOf(dp(20f), dp(20f), dp(20f), dp(20f), 0f, 0f, 0f, 0f) }
        clipToOutline = true
        elevation = dp(8f)
        addView(Sky(c, 34, 9, hollow = Look.private), LayoutParams(-1, -1))
        addView(View(c).apply { background = round(0x47FFFFFF, dp(2f)) }, LayoutParams(dp(36), dp(4), Gravity.CENTER_HORIZONTAL or Gravity.TOP).apply { topMargin = dp(10) })
        addView(heads, LayoutParams(-1, dp(48)).apply { topMargin = dp(24) })
        addView(scroll, LayoutParams(-1, -1).apply { topMargin = dp(76) })
        isClickable = true
        visibility = INVISIBLE
        contentDescription = "Trail"
        accessibilityPaneTitle = "Trail"
    }

    fun room(below: Int) = scroll.setPadding(0, 0, 0, below)

    /** Draws the rows anew, but only when something is different, and never under a finger. */
    fun fill(tabs: Tabs) {
        val tree = tabs.tree().filter { it.first.pin == null }.map { it.first to it.second.coerceAtMost(3) }
        val pins = tabs.pins()
        val closed = if (tabs.space == PRIVATE) emptyList() else tabs.closed.filter { it.space == tabs.space }.take(12)
        val names = Prefs.spaces.map { it.name }
        val afar = if (tabs.space == PRIVATE || !Prefs.syncTabs) emptyList() else Link.computers().mapNotNull { c -> Shared.of(c.id)?.tabs?.size?.takeIf { it > 0 }?.let { Triple(c.id, c.name, it) } }
        val now = afar + pins.map { listOf(it.id, it.name, it.place, it === tabs.active, it.session != null, it.playing && !it.muted, it.news, Signs.of(context, it)) } + tree.map { (t, level) -> listOf(t.id, t.name, level, t === tabs.active, t.session != null, t.playing, t.muted, t.parent) } + closed.map { it.time to it.title } + names + tabs.space + tabs.open.count { it.private }
        if (now == shown) return
        if (touched) { later = { fill(tabs) }; return }
        shown = now
        list.removeAllViews()
        rows.clear()
        heads(names, tabs)
        sky.fill(pins, tabs.active)
        list.addView(sky, -1, -2)
        link(pins, tree.map { it.first }, tabs.space)
        tree.forEachIndexed { i, (tab, level) ->
            val on = tab === tabs.active
            val rest = tree.subList(i + 1, tree.size)
            // Does the line at `k` go on below this row? At 0 always: the new tab is at its end.
            val through = BooleanArray(level) { k -> k == 0 || rest.takeWhile { it.second > k }.any { it.second == k + 1 } }
            val row = Row(level, i == 0, through, level == 0 || rest.firstOrNull()?.second == level + 1, on)
            row.add(context.text(tab.name, 15f, if (on) Look.TEXT else Look.SOFT), tab.name, { this.on.held(tab) }) { this.on.pick(tab) }
            if (tab.playing || tab.muted) row.addView(context.button(if (tab.muted) "Sound on for ${tab.name}" else "Mute ${tab.name}", Icon(context, if (tab.muted) Look.MUTE else Look.SOUND, 18, if (tab.muted) Look.MUTED else Look.ACCENT)) { this.on.mute(tab) }, dp(48), dp(48))
            val x = context.button("Close ${tab.name}", Icon(context, Look.CLOSE, 18, if (on) Look.SOFT else Look.NODE)) { goes(row) { this.on.shut(tab) } }
            row.addView(x, dp(48), dp(48))
            list.addView(row, -1, dp(48))
            rows[tab.id] = row
        }
        Row(0, tree.isEmpty(), BooleanArray(0), down = false, active = false, node = 2).also { r -> r.add(context.text(if (tabs.space == PRIVATE) "New private tab" else "New tab", 15f, Look.MUTED), "New tab") { on.fresh() }; list.addView(r, -1, dp(48)) }
        val loose = tabs.here.count { (it.pin == null || it.private) && !it.isHome }
        if (loose > 1) list.addView(word("Close all $loose tabs", dp(46)) { on.shutAll() }, LinearLayout.LayoutParams(-2, dp(48)))
        if (closed.isNotEmpty()) {
            list.addView(LinearLayout(context).apply {
                gravity = Gravity.CENTER_VERTICAL
                addView(context.text("Closed earlier", 12.5f, Look.MUTED).apply { setPadding(dp(46), 0, 0, 0) }, LinearLayout.LayoutParams(0, dp(48), 1f))
                addView(word("Clear", dp(14), "Clear the closed tabs") { on.forget(tabs.closed.filter { it.space == tabs.space }) }, LinearLayout.LayoutParams(-2, dp(48)))
            }, -1, dp(48))
            closed.forEachIndexed { i, gone ->
                val r = Row(0, i == 0, BooleanArray(0), i < closed.size - 1, false, node = if (i == 0) 3 else 4)
                r.add(context.text(gone.title, 15f, Look.CLOSED), "Relight ${gone.title}") { on.relight(gone) }
                r.addView(context.text("Relight", 13.5f, Look.ACCENT).apply { setPadding(dp(14), 0, dp(14), 0); setOnClickListener { on.relight(gone) }; importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }, -2, dp(48))
                r.addView(context.button("Forget ${gone.title}", Icon(context, Look.CLOSE, 18, Look.NODE)) { goes(r) { on.forget(listOf(gone)) } }, dp(48), dp(48))
                list.addView(r, -1, dp(48))
            }
        }
        for ((id, name, count) in afar) list.addView(context.text("$count open on $name", 13.5f, Look.SOFT).apply {
            gravity = Gravity.CENTER_VERTICAL; compoundDrawablePadding = dp(16); setPadding(dp(11), 0, dp(14), 0)
            setCompoundDrawablesWithIntrinsicBounds(Icon(context, Look.LAPTOP, 18, Look.MUTED), null, null, null)
            background = context.press(null, dp(8f)); setOnClickListener { on.onComputer(id) }
        }, LinearLayout.LayoutParams(-1, dp(48)))
    }

    // --- The lines from the free stars to what was opened from them, or they from it (G5) ---

    private val sky = FreeStars(c, on) { on.placed() }
    private val rows = HashMap<Int, Row>()
    /** Star and tab, and how much of its line is seen. */
    private val links = LinkedHashMap<Pair<Int, Int>, Float>()
    private var gone = emptyList<Path>()
    private var linked = -1
    private val thread = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x29FFFFFF; style = Paint.Style.STROKE; strokeWidth = dp(1f); if (Look.private) pathEffect = DashPathEffect(floatArrayOf(dp(3f), dp(4f)), 0f) }
    private val seen = HashMap<Pair<Int, Int>, Path>()
    private var fading: android.animation.ValueAnimator? = null

    private fun link(pins: List<Tab>, trail: List<Tab>, space: Int) {
        val now = pins.flatMap { p -> trail.filter { it.parent == p.id || p.parent == it.id }.map { p.id to it.id } }
        val same = linked == space && isOpen && Motion.on
        linked = space
        gone = if (same) links.keys.filter { it !in now }.mapNotNull { seen[it] } else emptyList()
        val fresh = if (same) now.filter { it !in links } else emptyList()
        links.keys.retainAll(now.toSet()); seen.keys.retainAll(now.toSet())
        for (l in now) links[l] = if (l in fresh) 0f else 1f
        fading?.cancel()
        if (gone.isEmpty() && fresh.isEmpty()) return
        fading = android.animation.ValueAnimator.ofFloat(0f, 1f).apply {
            duration = Motion.CALM; interpolator = Motion.IN_OUT
            addUpdateListener { a -> val s = a.animatedValue as Float; for (l in fresh) if (l in links) links[l] = s; left = 1 - s; list.invalidate() }
            addListener(object : android.animation.AnimatorListenerAdapter() { override fun onAnimationEnd(a: android.animation.Animator) { for (l in fresh) if (l in links) links[l] = 1f; gone = emptyList(); list.invalidate() } })
            start()
        }
    }
    private var left = 0f

    /** Out of the star, down a lane at the edge, and to the tab; behind everything else. */
    private fun lines(canvas: Canvas) {
        if (links.isEmpty() && gone.isEmpty()) return
        val s = canvas.save()
        for (p in pinsSeen()) canvas.clipOutPath(Path().apply { addCircle(p.first, p.second, dp(20f), Path.Direction.CW) })
        for ((l, share) in links) {
            val (x, y) = sky.middle(l.first)?.let { it.first + sky.left to it.second + sky.top } ?: continue
            val row = rows[l.second] ?: continue
            val end = row.top + row.height / 2f
            val lane = dp(7f)
            val turn = minOf(y + dp(44f), end - dp(10f))
            val path = Path().apply { moveTo(x, y); cubicTo(x, y + dp(34f), lane, turn - dp(22f), lane, turn); lineTo(lane, end - dp(8f)); quadTo(lane, end, lane + dp(8f), end); lineTo(row.edge, end) }
            seen[l] = path
            thread.alpha = (0x29 * share).toInt(); canvas.drawPath(path, thread)
        }
        thread.alpha = (0x29 * left).toInt()
        for (p in gone) canvas.drawPath(p, thread)
        canvas.restoreToCount(s)
    }
    private fun pinsSeen() = sky.middles().map { it.first + sky.left to it.second + sky.top }

    private fun word(name: String, left: Int, said: String = name, act: () -> Unit) = context.text(name, 13.5f, Look.SOFT).apply {
        setPadding(left, 0, dp(14), 0); background = context.press(null, dp(8f)); contentDescription = said; setOnClickListener { act() }
    }

    /** The spaces, private tabs and settings. */
    private fun heads(names: List<String>, tabs: Tabs) {
        heads.removeAllViews()
        for ((i, name) in names.withIndex()) {
            val here = tabs.space == i
            heads.addView(context.text(name, 14f, if (here) Look.TEXT else Look.MUTED).apply {
                setPadding(dp(12), 0, dp(8), 0); compoundDrawablePadding = dp(8)
                setCompoundDrawablesWithIntrinsicBounds(if (here) context.star(12, Look.STRONG) else Dot(context, Look.NODE), null, null, null)
                background = context.press(null, dp(24f))
                contentDescription = if (here) "$name, open now" else "Space $name"
                setOnClickListener { on.space(i) }
            }, LinearLayout.LayoutParams(-2, dp(48), 0f))
        }
        heads.addView(View(context), LinearLayout.LayoutParams(0, 1, 1f))
        val hidden = tabs.space == PRIVATE
        heads.addView(context.button(if (hidden) "Private tabs, open now" else "Private tabs", Icon(context, Look.MOON, 20, if (hidden) Look.ACCENT else Look.SOFT)) { on.space(if (hidden) -1 else PRIVATE) }, dp(48), dp(48))
        heads.addView(context.button("Settings", Icon(context, Look.TUNE, 20, Look.SOFT)) { on.settings() }, dp(48), dp(48))
    }

    /** A closed tab's row fades and folds, then it is taken out. */
    private fun goes(row: View, then: () -> Unit) {
        if (row.tag == true) return
        row.tag = true
        if (!Motion.on) { then(); return }
        val h = row.height
        android.animation.ValueAnimator.ofFloat(1f, 0f).apply {
            duration = Motion.CALM; interpolator = Motion.IN_OUT
            addUpdateListener { row.alpha = (it.animatedValue as Float * 2 - 1).coerceAtLeast(0f); row.layoutParams = row.layoutParams.apply { height = (h * it.animatedValue as Float).toInt().coerceAtLeast(1) } }
            addListener(object : android.animation.AnimatorListenerAdapter() { override fun onAnimationEnd(a: android.animation.Animator) = then() })
            start()
        }
    }

    override fun dispatchTouchEvent(e: MotionEvent): Boolean {
        if (!finds(isOpen, e)) return false
        touched = e.actionMasked != MotionEvent.ACTION_UP && e.actionMasked != MotionEvent.ACTION_CANCEL
        val r = super.dispatchTouchEvent(e)
        // After the tap itself, which Android hands out a moment later.
        if (!touched) post { if (!touched) later?.let { later = null; it() } }
        return r
    }

    /** `node`: 0 a tab, 2 new tab, 3 and 4 closed ones. Rows draw their own piece of the lines. */
    @SuppressLint("ViewConstructor")
    private inner class Row(val level: Int, val first: Boolean, val through: BooleanArray, val down: Boolean, val active: Boolean, val node: Int = 0) : LinearLayout(context) {
        private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x29FFFFFF; style = Paint.Style.STROKE; strokeWidth = dp(1f); if (Look.private) { pathEffect = DashPathEffect(floatArrayOf(dp(3f), dp(4f)), 0f) }; if (node > 2) { color = 0x1FFFFFFF; pathEffect = DashPathEffect(floatArrayOf(dp(2f), dp(5f)), 0f) } }
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
        private val star = if (node == 2) Icon(context, Look.PLUS, 11, Look.MUTED, 2.4f) else Icon(context, Look.STAR, 16, Look.ACCENT, filled = !Look.private)
        private val bend = Path()
        private val dashes = DashPathEffect(floatArrayOf(dp(3f), dp(3f)), 0f)

        init {
            gravity = Gravity.CENTER_VERTICAL
            setWillNotDraw(false)
            background = context.press(if (active) round(0x12FFFFFF, dp(8f)) else null, dp(8f))
        }

        fun add(t: android.widget.TextView, name: String, hold: (() -> Unit)? = null, act: () -> Unit) {
            if (hold != null) t.setOnLongClickListener { hold(); true }
            t.setPadding(dp(46 + 20 * level), 0, 0, 0)
            t.contentDescription = if (active) "$name, open now" else name
            t.setOnClickListener { act() }
            addView(t, LayoutParams(0, dp(48), 1f))
        }

        /** Where a line from a free star ends. */
        val edge get() = left + x(level) - dp(if (active) 12f else 6f)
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
                    fill.color = if (active) Look.accent(0x66) else 0x47FFFFFF
                    fill.pathEffect = if (active) null else dashes
                    canvas.drawCircle(cx, mid, r - dp(.5f), fill)
                    fill.pathEffect = null
                    val s = star.intrinsicWidth / 2
                    star.setBounds((cx - s).toInt(), (mid - s).toInt(), (cx + s).toInt(), (mid + s).toInt()); star.draw(canvas)
                }
                else -> {
                    fill.color = Look.BG; canvas.drawCircle(cx, mid, dp(6f), fill); fill.color = Look.NODE
                    if (Look.private) { fill.style = Paint.Style.STROKE; fill.strokeWidth = dp(1.4f) }
                    canvas.drawCircle(cx, mid, dp(3.5f), fill)
                    fill.style = Paint.Style.FILL
                }
            }
        }
    }

    /** Follows the finger. */
    fun at(up: Float) {
        if (visibility != VISIBLE) visibility = VISIBLE
        spring.put((height - up).coerceIn(0f, height.toFloat()))
    }

    /** `speed`: of the finger that let go, in pixels a second, down. */
    fun settle(open: Boolean, speed: Float = 0f) {
        isOpen = open
        if (height == 0) { post { settle(open) }; return }
        if (visibility != VISIBLE) { if (!open) { on.opened(0f); return }; spring.put(height.toFloat()); visibility = VISIBLE }
        spring.run(if (open) 0f else height.toFloat(), speed) { if (!open) visibility = INVISIBLE; on.opened(if (open) 1f else 0f) }
    }

    fun toActive(tabs: Tabs) { val id = tabs.active.id; scroll.post { scroll.scrollTo(0, ((rows[id]?.top ?: 0) - scroll.height / 3).coerceAtLeast(0)) } }

    // Pulling down: from the handle, or from the list when it is at its top.
    private var y0 = 0f
    private var pulling = false
    private var speed: VelocityTracker? = null

    override fun onInterceptTouchEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_DOWN) { y0 = e.rawY; pulling = false; speed?.recycle(); speed = VelocityTracker.obtain() }
        if (e.actionMasked == MotionEvent.ACTION_MOVE && e.rawY - y0 > slop && scroll.scrollY == 0) { pulling = true; y0 = e.rawY; return true }
        return false
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        val c = MotionEvent.obtain(e); c.setLocation(e.rawX, e.rawY); speed?.addMovement(c); c.recycle()
        when (e.actionMasked) {
            MotionEvent.ACTION_MOVE -> { if (!pulling) { pulling = true; y0 = e.rawY }; at(height - (e.rawY - y0).coerceAtLeast(0f)) }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> if (pulling) {
                speed?.computeCurrentVelocity(1000)
                val v = speed?.yVelocity ?: 0f
                settle(translationY + v * .15f < height * .35f, v)
                pulling = false
            }
        }
        return true
    }
}
