package browser.constellations

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PathMeasure
import android.text.Editable
import android.text.InputType
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextWatcher
import android.text.style.ForegroundColorSpan
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.math.abs

/** The desktop says "Ask"; there is no AI in this version. */
val HINT get() = if (Ai.on) "Ask or enter an address" else "Search or enter an address"

/** The number of tabs in its ring. Centred by the shapes of the digits: a line of text leaves room below them and beside a "1". */
private class Count(c: Context) : View(c) {
    var text = "1"; set(v) { if (field != v) { field = v; invalidate() } }
    private val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Look.SOFT; typeface = Look.font(c, 600); textSize = android.util.TypedValue.applyDimension(android.util.TypedValue.COMPLEX_UNIT_SP, 12f, resources.displayMetrics).coerceAtMost(dp(15f)) }
    private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Look.SOFT; style = Paint.Style.STROKE; strokeWidth = dp(1.5f) }
    private val box = android.graphics.Rect()
    override fun onDraw(canvas: Canvas) {
        val x = width / 2f; val y = height / 2f
        canvas.drawCircle(x, y, minOf(x, y) - ring.strokeWidth / 2, ring)
        ink.getTextBounds(text, 0, text.length, box)
        canvas.drawText(text, x - box.exactCenterX(), y - box.exactCenterY(), ink)
    }
}

/** The bar at the bottom. Swipe up or tap the number: trail. Sideways: next tab. Hold: page menu. */
@SuppressLint("ViewConstructor")
class Helm(c: Context, private val on: Actions) : FrameLayout(c) {
    interface Actions {
        fun back()
        fun edit()
        fun trail()
        fun menu()
        /** The pill is held: its card. */
        fun deck()
        /** The page follows the finger sideways; `speed` (points a second, to the right) when it lifts. */
        fun slide(dx: Float, speed: Float?)
        /** A finger is on the bar. */
        fun touched()
        /** The trail follows the finger: `up` points above where it began; `speed` (points a second, up) when it lifts. */
        fun pull(up: Float, speed: Float?)
        fun typed(text: String)
        fun go(text: String)
        fun cancel()
        fun find(text: String, back: Boolean)
    }

    enum class Mode { SHOW, EDIT, FIND }

    var mode = Mode.SHOW
        private set
    private val show = row()
    private val edit = row()
    private val back = c.button("Back", Icon(c, Look.BACK, 20, Look.SOFT)) { on.back() }
    private val lock = View(c)
    private val address = c.text("", 15f)
    private val count = Count(c)
    private val trail = FrameLayout(c)
    private val field = EditText(c)
    private val found = c.text("", 13f, Look.MUTED)
    private val clear: View
    private val go: View
    private val previous: View
    /** Asking the AI, when there is no room for the suggestions above the bar: a phone on its side with its keyboard. */
    private val ask = c.text("Ask", 14f, Look.ACCENT, 600)
    private val light = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Look.ACCENT; style = Paint.Style.STROKE; strokeWidth = dp(1.5f); strokeCap = Paint.Cap.ROUND }
    private var shown = 0f
    private var fade = 0f
    private var run: ValueAnimator? = null
    private val slop = ViewConfiguration.get(c).scaledTouchSlop
    private val shell = Shell(dp(.7f))
    /** 0 the bar, 1 the pill. */
    private var small = 0f

    private fun row() = LinearLayout(context).apply { gravity = Gravity.CENTER_VERTICAL; minimumHeight = dp(56); setPadding(dp(4), dp(4), dp(4), dp(4)) }

    init {
        background = shell
        elevation = dp(10f)
        val size = dp(48)
        show.addView(back, size, size)
        val middle = LinearLayout(c).apply { gravity = Gravity.CENTER_VERTICAL; setPadding(dp(8), 0, dp(8), 0) }
        middle.addView(lock, LinearLayout.LayoutParams(dp(14), dp(14)).apply { marginEnd = dp(10) })
        middle.addView(address, LinearLayout.LayoutParams(0, size, 1f))
        middle.contentDescription = "Address"
        middle.background = c.press(null, dp(24f))
        middle.setOnClickListener { on.edit() }
        show.addView(middle, LinearLayout.LayoutParams(0, size, 1f))
        trail.addView(count, LayoutParams(dp(24), dp(24), Gravity.CENTER))
        trail.background = c.press(null, dp(24f))
        trail.setOnClickListener { on.trail() }
        show.addView(trail, size, size)
        show.addView(c.button("Page menu", Icon(c, Look.MORE, 20, Look.SOFT)) { on.menu() }, size, size)
        addView(show, LayoutParams(-1, -2))

        edit.addView(android.widget.ImageView(c).apply { setImageDrawable(c.star(16)); scaleType = android.widget.ImageView.ScaleType.CENTER; importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }, size, size)
        field.apply {
            background = null
            setPadding(0, 0, 0, 0)
            textSize = 15f
            typeface = Look.font(c, 400)
            setTextColor(Look.TEXT); setHintTextColor(Look.MUTED)
            isSingleLine = true
            setSelectAllOnFocus(true)
            // No suggestions strip, and keyboards are asked not to learn addresses.
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            imeOptions = EditorInfo.IME_ACTION_GO or EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            setOnEditorActionListener { _, _, _ -> submit(); true }
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, n: Int) = Unit
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, n: Int) = Unit
                override fun afterTextChanged(s: Editable) {
                    clear.visibility = if (s.isEmpty() && mode == Mode.EDIT) GONE else VISIBLE
                    if (mode == Mode.EDIT) on.typed(s.toString()) else if (mode == Mode.FIND) on.find(s.toString(), false)
                }
            })
        }
        clear = c.button("Clear", Icon(c, Look.CLOSE, 18, Look.SOFT)) { if (mode == Mode.FIND) on.cancel() else field.setText("") }
        go = c.button("Go", android.graphics.drawable.InsetDrawable(android.graphics.drawable.LayerDrawable(arrayOf(round(Look.ACCENT, dp(20f)), Icon(c, Look.UP, 18, Look.ON_ACCENT, 2f))).apply {
            setLayerSize(0, dp(40), dp(40)); setLayerSize(1, dp(18), dp(18)); setLayerGravity(1, Gravity.CENTER)
        }, 0)) { submit() }
        previous = c.button("Previous match", Icon(c, Look.UP, 18, Look.SOFT)) { on.find(field.text.toString(), true) }
        edit.addView(field, LinearLayout.LayoutParams(0, size, 1f))
        edit.addView(found)
        edit.addView(previous, size, size)
        edit.addView(clear, size, size)
        ask.gravity = Gravity.CENTER; ask.setPadding(dp(14), 0, dp(14), 0); ask.background = c.press(null, dp(24f)); ask.visibility = GONE
        edit.addView(ask, LinearLayout.LayoutParams(-2, size))
        edit.addView(go, size, size)
        edit.visibility = GONE
        addView(edit, LayoutParams(-1, -2))
        setWillNotDraw(false)
        addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> edges() }
    }

    private fun submit() { if (mode == Mode.FIND) on.find(field.text.toString(), false) else on.go(field.text.toString()) }

    fun state(tab: Tab, tabs: Int) {
        back.visibility = if (tab.isHome) GONE else VISIBLE
        lock.visibility = if (tab.isHome) GONE else VISIBLE
        lock.background = Icon(context, if (tab.safe) Look.LOCK else Look.UNLOCKED, 14, if (tab.safe) Look.MUTED else Look.WARN)
        address.text = if (tab.isHome) SpannableStringBuilder(HINT).apply { setSpan(ForegroundColorSpan(Look.MUTED), 0, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) } else shownAddress(tab)
        count.text = if (tabs > 99) "∞" else tabs.toString()
        trail.contentDescription = "Open the trail, $tabs tabs"
        progress(if (tab.isHome) 100 else tab.progress)
    }

    private fun shownAddress(tab: Tab): CharSequence {
        val s = SpannableStringBuilder()
        if (!tab.safe) s.append("Not secure  ", ForegroundColorSpan(Look.WARN), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        s.append(Address.site(tab.url).ifEmpty { tab.url })
        // What comes after the site's name is shown whole or not at all: a cut piece says nothing.
        val path = Address.path(tab.url)
        if (address.width > 0 && address.paint.measureText("$s$path") <= address.width) s.append(path, ForegroundColorSpan(Look.MUTED), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        return s
    }

    /** From the bar (0) to the pill (1), which is `width` wide, `high` high and stands `drop` lower. */
    fun shrink(share: Float, width: Float, high: Float, drop: Float) {
        val crossed = small < .5f != share < .5f
        small = share
        if (crossed) edges()
        shell.small(share, width, high, drop)
        if (mode == Mode.SHOW) {
            if (share > 0f) show.animate().cancel()
            show.alpha = (1 - share * 2.2f).coerceAtLeast(0f)
            show.visibility = if (share < .45f) VISIBLE else INVISIBLE
        }
        invalidateOutline(); invalidate()
    }

    /** Android's Back gesture begins at the screen's edges, where the bar is swiped too. The bar comes first; the pill doesn't reach there. */
    private fun edges() { systemGestureExclusionRects = if (small < .5f) listOf(android.graphics.Rect(-left, 0, width + left, height)) else emptyList() }

    private fun cross(out: View, into: View) {
        out.animate().cancel(); into.animate().cancel()
        into.alpha = 0f; into.visibility = VISIBLE
        into.animate().alpha(1f).setDuration(Motion.CALM).setInterpolator(Motion.OUT).start()
        out.animate().alpha(0f).setDuration(Motion.QUICK).setInterpolator(Motion.OUT).withEndAction { out.visibility = GONE }.start()
    }

    fun begin(m: Mode, text: String, hint: String) {
        mode = Mode.SHOW // the text that is put in is not typed
        field.setText(text)
        field.hint = hint
        mode = m
        found.text = ""
        offer("", null)
        val finding = m == Mode.FIND
        previous.visibility = if (finding) VISIBLE else GONE
        found.visibility = previous.visibility
        go.contentDescription = if (finding) "Next match" else "Go"
        clear.contentDescription = if (finding) "Close find in page" else "Clear"
        clear.visibility = if (text.isEmpty() && !finding) GONE else VISIBLE
        cross(show, edit)
        field.requestFocus()
        android.text.Selection.setSelection(field.text, field.length(), 0) // all of it, seen from its beginning
        post { context.getSystemService(InputMethodManager::class.java).showSoftInput(field, 0) }
    }

    fun offer(text: String, then: (() -> Unit)?) { ask.visibility = if (then == null) GONE else VISIBLE; ask.contentDescription = "$text, Ask"; ask.setOnClickListener { then?.invoke() } }
    fun matches(text: String) { found.text = text }
    fun put(text: String) { field.setText(text); field.setSelection(text.length) }

    fun end() {
        if (mode == Mode.SHOW) return
        mode = Mode.SHOW
        context.getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(windowToken, 0)
        field.clearFocus()
        cross(edit, show)
    }

    /** The light that runs once around the bar while a page loads. */
    fun progress(p: Int) {
        run?.cancel()
        if (p >= 100 && fade == 0f) return
        val to = p / 100f
        if (to < shown) shown = 0f
        if (p < 100) fade = 1f
        run = ValueAnimator.ofFloat(shown, to).apply {
            duration = 300
            addUpdateListener { shown = it.animatedValue as Float; if (p >= 100) fade = 1f - it.animatedFraction * it.animatedFraction; invalidate() }
            start()
        }
    }

    override fun dispatchDraw(canvas: Canvas) {
        super.dispatchDraw(canvas)
        if (fade > 0.01f && shown > 0f) {
            val r = shell.r
            val s = canvas.save(); canvas.translate(r.left, r.top)
            if (small < 1f) drawLight(canvas, r.width(), r.height(), light, shown, fade * (1 - small))
            canvas.restoreToCount(s)
        }
        else if (shown >= 1f) shown = 0f
    }

    // --- Gestures ---
    private var startX = 0f
    private var startY = 0f
    private var way = 0 // 0 not yet, 1 up, 2 sideways, 3 over
    private var speed: VelocityTracker? = null
    private val hold = Runnable { way = 3; performHapticFeedback(HapticFeedbackConstants.LONG_PRESS); if (small >= .5f) on.deck() else on.menu() }

    override fun onInterceptTouchEvent(e: MotionEvent) = mode == Mode.SHOW && small < .5f

    @SuppressLint("ClickableViewAccessibility") // a tap is handed to the button below the finger
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (mode != Mode.SHOW) return true
        if (small >= .5f && e.actionMasked == MotionEvent.ACTION_DOWN) return false // the page's, beside the pill
        gesture(e) { val v = under(e); letGo(); v?.performClick() }
        return true
    }

    /** Swipes and holding, on the bar and on the pill alike. */
    fun gesture(e: MotionEvent, tap: () -> Unit) {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                startX = e.rawX; startY = e.rawY; way = 0
                speed?.recycle(); speed = VelocityTracker.obtain()
                postDelayed(hold, 480)
                on.touched()
                if (small < .5f) under(e)?.isPressed = true
            }
            MotionEvent.ACTION_MOVE -> {
                val dx = e.rawX - startX; val up = startY - e.rawY
                decide(dx, up)
                track(e)
                if (way == 1) on.pull(up, null)
                if (way == 2) { on.slide(dx, null); show.translationX = (dx * .12f).coerceIn(-dp(24f), dp(24f)) }
            }
            MotionEvent.ACTION_UP -> {
                track(e)
                speed?.computeCurrentVelocity(1000)
                val dx = e.rawX - startX
                decide(dx, startY - e.rawY) // when the app was busy, the lifting can be the first that is heard of a swipe
                when (way) {
                    0 -> tap()
                    1 -> on.pull(startY - e.rawY, -(speed?.yVelocity ?: 0f))
                    2 -> on.slide(dx, speed?.xVelocity ?: 0f)
                }
                finish()
            }
            MotionEvent.ACTION_CANCEL -> { if (way == 1) on.pull(0f, 0f); if (way == 2) on.slide(0f, 0f); finish() }
        }
    }

    private fun decide(dx: Float, up: Float) {
        if (way != 0 || (abs(dx) <= slop && abs(up) <= slop)) return
        letGo()
        way = if (up > abs(dx)) 1 else if (abs(dx) > abs(up)) 2 else 3
    }

    private fun track(e: MotionEvent) { val c = MotionEvent.obtain(e); c.setLocation(e.rawX, e.rawY); speed?.addMovement(c); c.recycle() }
    private fun finish() { letGo(); show.animate().translationX(0f).setDuration(Motion.CALM).setInterpolator(Motion.OUT).start(); speed?.recycle(); speed = null; way = 3 }
    private fun letGo() { removeCallbacks(hold); for (i in 0 until show.childCount) show.getChildAt(i).isPressed = false }
    private fun under(e: MotionEvent): View? { for (i in 0 until show.childCount) show.getChildAt(i).let { if (it.visibility == VISIBLE && e.x >= it.left && e.x < it.right) return it }; return null }
}

/** The dark shape behind the bar, which draws together into the pill. */
private class Shell(hair: Float) : android.graphics.drawable.Drawable() {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Look.SURFACE }
    private val edge = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = EDGE; style = Paint.Style.STROKE; strokeWidth = hair.coerceAtLeast(1f) }
    private var pill = 0f
    val r = android.graphics.RectF()
    private var share = 0f; private var narrow = 0f; private var drop = 0f
    fun small(s: Float, width: Float, high: Float, lower: Float) { share = s; narrow = width; pill = high; drop = lower; shape(); invalidateSelf() }
    private fun shape() {
        val w = bounds.width() + (narrow - bounds.width()) * share
        val h = bounds.height() + (pill - bounds.height()) * share
        val x = bounds.exactCenterX(); val y = bounds.exactCenterY() + drop * share
        r.set(x - w / 2, y - h / 2, x + w / 2, y + h / 2)
    }
    override fun onBoundsChange(b: android.graphics.Rect) = shape()
    override fun draw(canvas: Canvas) {
        canvas.drawRoundRect(r, r.height() / 2, r.height() / 2, paint)
        val i = edge.strokeWidth / 2
        canvas.drawRoundRect(r.left + i, r.top + i, r.right - i, r.bottom - i, r.height() / 2 - i, r.height() / 2 - i, edge)
    }
    override fun getOutline(o: android.graphics.Outline) = o.setRoundRect(r.left.toInt(), r.top.toInt(), r.right.toInt(), r.bottom.toInt(), r.height() / 2)
    override fun setAlpha(a: Int) { paint.alpha = a }
    override fun setColorFilter(f: android.graphics.ColorFilter?) { paint.colorFilter = f }
    @Deprecated("Deprecated in Java") override fun getOpacity() = android.graphics.PixelFormat.TRANSLUCENT
}

private val outline = Path()
private val part = Path()
private val measure = PathMeasure()

/** A line along a rounded box from its top middle, clockwise, as far as `share`. */
fun drawLight(canvas: Canvas, w: Float, h: Float, paint: Paint, share: Float, alpha: Float) {
    val i = paint.strokeWidth / 2; val r = h.coerceAtMost(w) / 2 - i
    outline.reset()
    outline.moveTo(w / 2, i)
    outline.lineTo(w - i - r, i)
    outline.arcTo(w - i - 2 * r, i, w - i, i + 2 * r, -90f, 90f, false)
    outline.lineTo(w - i, h - i - r)
    outline.arcTo(w - i - 2 * r, h - i - 2 * r, w - i, h - i, 0f, 90f, false)
    outline.lineTo(i + r, h - i)
    outline.arcTo(i, h - i - 2 * r, i + 2 * r, h - i, 90f, 90f, false)
    outline.lineTo(i, i + r)
    outline.arcTo(i, i, i + 2 * r, i + 2 * r, 180f, 90f, false)
    outline.close()
    measure.setPath(outline, false)
    part.reset()
    measure.getSegment(0f, measure.length * share.coerceIn(0f, 1f), part, true)
    paint.alpha = (alpha * 255).toInt()
    canvas.drawPath(part, paint)
}

/**
 * What the bar becomes while a page is read: the site's name. While something goes on, that instead: what plays or is being
 * downloaded, how far it is, and a button for each of the two things most often wanted. The bar draws the shape behind it.
 */
@SuppressLint("ViewConstructor")
class Pill(c: Context, private val helm: Helm, private val shaped: () -> Unit, private val deck: () -> Unit, tap: () -> Unit) : FrameLayout(c) {
    private val name: TextView = c.text("", 13f)
    private val light = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Look.ACCENT; style = Paint.Style.STROKE; strokeWidth = dp(1.5f); strokeCap = Paint.Cap.ROUND }
    private var share = 1f
    private val body = object : LinearLayout(c) {
        override fun dispatchDraw(canvas: Canvas) { super.dispatchDraw(canvas); if (share < 1f) drawLight(canvas, width.toFloat(), height.toFloat(), light, share, 1f) else if (read > .02f) drawLight(canvas, width.toFloat(), height.toFloat(), light, read, .7f) }
    }
    private val ring = Ring(c)
    private val title = c.text("", 13f, Look.TEXT, 500)
    private val note = c.text("", 11f, Look.MUTED)
    private val save = c.button("Download the video", Icon(c, Look.SAVE, 18, Look.SOFT)) { live?.let { l -> l.save?.invoke() ?: l.side?.run?.invoke() } }
    /** How much of the page's article is read, drawn around the site's name. */
    private var read = -1f
    private val more = LinearLayout(c)
    var live: Live? = null
        private set
    private var looks: List<Any?>? = null
    private var grow: ValueAnimator? = null

    /** How large the shape behind it is, on its way from one size to the other. */
    var wide = 0f; private set
    var high = dp(32f); private set

    init {
        body.gravity = Gravity.CENTER_VERTICAL
        body.setPadding(dp(16), 0, dp(16), 0)
        name.maxWidth = dp(240)
        name.compoundDrawablePadding = dp(8)
        body.addView(name)
        addView(body, LayoutParams(-2, dp(32), Gravity.CENTER))
        more.gravity = Gravity.CENTER_VERTICAL
        more.addView(ring, dp(48), dp(48))
        val words = LinearLayout(c).apply { orientation = LinearLayout.VERTICAL }
        title.maxWidth = dp(168); note.maxWidth = dp(168)
        for (v in listOf(title, note)) words.addView(v, LinearLayout.LayoutParams(-2, -2)) // as wide as what is written, each time
        note.setPadding(0, dp(3), 0, 0)
        more.addView(words, LinearLayout.LayoutParams(-2, -2).apply { marginStart = dp(4); marginEnd = dp(18) })
        more.addView(save, dp(48), dp(48))
        more.visibility = GONE
        addView(more, LayoutParams(-2, dp(48), Gravity.CENTER))
        ring.setOnClickListener { live?.turn?.invoke() }
        clipToPadding = false; clipChildren = false
        setPadding(dp(16), 0, dp(16), 0)
        elevation = dp(11f) // before the bar's shape
        contentDescription = "Show the bar"
        setOnClickListener { tap() }
        // By touch this is the bar's own gesture; here for a keyboard and for TalkBack.
        setOnLongClickListener { deck(); true }
        accessibilityDelegate = object : AccessibilityDelegate() {
            override fun onInitializeAccessibilityNodeInfo(host: View, info: android.view.accessibility.AccessibilityNodeInfo) {
                super.onInitializeAccessibilityNodeInfo(host, info)
                info.addAction(android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_LONG_CLICK, "Show all it can do"))
            }
        }
        isFocusable = true
        addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> fit() }
    }

    /** Every touch is looked at here first: the bar's swipes begin on its buttons too. */
    override fun onInterceptTouchEvent(e: MotionEvent) = true
    @SuppressLint("ClickableViewAccessibility") // a tap still ends in performClick
    override fun onTouchEvent(e: MotionEvent): Boolean { val b = under(e); if (e.actionMasked == MotionEvent.ACTION_DOWN) b?.isPressed = true; helm.gesture(e) { (b ?: this).performClick() }; if (e.actionMasked != MotionEvent.ACTION_DOWN) { val out = b == null || e.actionMasked != MotionEvent.ACTION_MOVE; if (out) { ring.isPressed = false; save.isPressed = false } }; return true }
    private fun under(e: MotionEvent): View? = if (more.visibility != VISIBLE) null else listOf<View>(ring, save).firstOrNull { it.visibility == VISIBLE && e.x >= more.left + it.left && e.x < more.left + it.right }

    fun state(tab: Tab) {
        val fine = tab.safe
        name.text = Address.name(tab.url).ifEmpty { tab.name }
        name.setCompoundDrawablesWithIntrinsicBounds(Icon(context, if (fine) Look.LOCK else Look.UNLOCKED, 12, if (fine) Look.MUTED else Look.WARN), null, null, null)
        share = tab.progress / 100f
        read = tab.read
        body.invalidate()
    }

    fun state(l: Live?) {
        live = l
        val now = l?.looks()
        if (now != looks) {
            looks = now
            val was = more.visibility == VISIBLE
            if (l != null) {
                title.text = l.title; note.text = l.note; note.visibility = if (l.note.isEmpty()) GONE else VISIBLE
                ring.sign(l.sign); ring.contentDescription = l.does
                ring.colour = if (l.kind == Live.Kind.USES) Look.WARN else Look.ACCENT
                val side = if (l.save != null) Act(Look.SAVE, "Download the video", l.save) else l.side
                save.visibility = if (side != null) VISIBLE else GONE
                if (side != null) { save.contentDescription = side.name; (save as android.widget.ImageView).setImageDrawable(Icon(context, side.sign, 18, Look.SOFT)) }
            }
            if (was != (l != null)) {
                val (out, into) = if (was) more to body else body to more
                out.visibility = GONE; into.visibility = VISIBLE
                into.animate().cancel(); into.alpha = 0f; into.animate().alpha(1f).setDuration(Motion.CALM).setInterpolator(Motion.OUT).start()
            }
        }
        tick()
    }
    fun tick() { live?.let { ring.share = it.share().coerceAtLeast(0f) } }

    /** The shape goes to the size of what is in it now. */
    private fun fit() {
        val v = if (more.visibility == VISIBLE) more else body
        val w = v.width.toFloat(); val h = v.height.toFloat()
        if (w == 0f || goal == w to h) return
        goal = w to h
        grow?.cancel()
        val w0 = wide; val h0 = high
        fun at(s: Float) { wide = w0 + (w - w0) * s; high = h0 + (h - h0) * s; shaped() }
        if (w0 == 0f || !Motion.on || visibility != VISIBLE) { post { at(1f) }; return }
        grow = ValueAnimator.ofFloat(0f, 1f).apply { duration = Motion.CALM; interpolator = Motion.OUT; addUpdateListener { at(it.animatedValue as Float) }; start() }
    }
    private var goal = 0f to 0f
}
