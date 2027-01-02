package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.drawable.Drawable
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView

/** The cards above the bar: page menu, suggestions, questions from pages. One at a time. */
@SuppressLint("ViewConstructor")
class Cards(c: Context, private val bar: Helm, behind: () -> Backdrop?, private val shown: (Boolean, Boolean) -> Unit) : FrameLayout(c) {
    private val pane = Pane(this, dp(20f), behind)
    private val scroll = object : ScrollView(c) {
        override fun onMeasure(w: Int, h: Int) = super.onMeasure(w, MeasureSpec.makeMeasureSpec(MeasureSpec.getSize(h), MeasureSpec.AT_MOST))
        override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) { super.onLayout(changed, l, t, r, b); if (low) scrollTo(0, ((getChildAt(0)?.height ?: 0) - height).coerceAtLeast(0)) }
        @android.annotation.SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(e: android.view.MotionEvent): Boolean { if (e.actionMasked == android.view.MotionEvent.ACTION_MOVE) low = false; return super.onTouchEvent(e) }
    }
    /** What matters most stands lowest: when not everything has room, that is what is seen. */
    private var low = false
    private var gone: (() -> Unit)? = null
    var isOpen = false
        private set
    private val size = Spring(420f, .8f) { h -> layoutParams = layoutParams.apply { height = if (h == goal) -2 else h.toInt() } }
    private var goal = 0f

    init {
        background = pane
        clipToOutline = true
        elevation = dp(9f) // behind the bar, which it comes out of
        isClickable = true
        visibility = INVISIBLE
        alpha = 0f
        scroll.slimBar()
        addView(scroll, LayoutParams(-1, -2))
        addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> if (flow.isRunning) draw(flow.at / 1000) }
    }

    /** Out of the bar and back into it. */
    private val flow = Spring(340f, .74f) { draw(it / 1000) }
    private fun draw(s: Float) {
        if (s == 1f) { pane.whole(); scroll.alpha = 1f; invalidateOutline(); return }
        // One shape with the bar at first; half way it lets go.
        val q = bar.shape
        val x = bar.left - left + q.centerX(); val y = (bar.top - top + q.centerY()).coerceAtLeast(height.toFloat())
        val half = (q.width() / 2 - dp(14f)).coerceAtLeast(dp(20f))
        val free = ((s - .45f) / .5f).coerceIn(0f, 1f).let { it * it * (3 - 2 * it) }
        val across = if (s < 1) 1 - (1 - (s * 1.25f).coerceIn(0f, 1f)).let { it * it } else 1 + (s - 1) * .25f
        pane.shape((x - half) * (1 - across), y * (1 - s), x + half + (width - x - half) * across, y + (height - y) * free)
        scroll.alpha = ((s - .4f) / .45f).coerceIn(0f, 1f)
        invalidateOutline()
    }
    /** On its way back it answers to no finger any more, nor does it keep one from what it lay over. */
    override fun dispatchTouchEvent(e: android.view.MotionEvent) = finds(isOpen, e) && super.dispatchTouchEvent(e)
    override fun onInterceptTouchEvent(e: android.view.MotionEvent) = !isOpen || super.onInterceptTouchEvent(e)

    fun column(pad: Int = 0) = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL; setPadding(pad, pad, pad, pad) }

    /** `closed` runs when the card goes away without an answer. `update`: the same card with new content. `low`: see above. */
    fun open(content: View, dim: Boolean = true, update: Boolean = false, low: Boolean = false, closed: () -> Unit = {}) {
        val before = if (update) null else gone
        gone = closed
        before?.invoke()
        val was = if (isOpen && isLaidOut) height else 0
        scroll.removeAllViews()
        content.onGlass()
        scroll.addView(content, ViewGroup.LayoutParams(-1, -2))
        scroll.scrollTo(0, 0)
        this.low = low
        isOpen = true
        grow(was)
        if (!Motion.swings) { pane.whole(); scroll.alpha = 1f; appear(true, dp(16f)) }
        else if (!update || visibility != VISIBLE) {
            if (visibility != VISIBLE) { flow.put(0f); alpha = 1f; translationY = 0f; visibility = VISIBLE }
            post { if (isOpen) flow.run(1000f) } // once it has its size
        }
        shown(true, dim)
    }

    /** From the size it had to the size of what is in it now. */
    private fun grow(was: Int) {
        goal = 0f; size.put(0f)
        if (was == 0 || !Motion.swings) return
        val p = layoutParams as MarginLayoutParams
        measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec((parent as View).height - p.topMargin - p.bottomMargin, MeasureSpec.AT_MOST))
        val to = measuredHeight
        if (to == was) return
        goal = -1f; size.put(was.toFloat())
        goal = to.toFloat(); size.run(goal)
    }

    /** Away with it. `answered`: a button did it, so nobody has to be told. */
    fun close(answered: Boolean = false) {
        if (!isOpen) return
        isOpen = false
        val g = gone; gone = null
        if (Motion.swings) { tag = false; flow.run(0f) { if (!isOpen) visibility = INVISIBLE } } else appear(false, dp(12f))
        shown(false, false)
        if (!answered) g?.invoke()
    }

    fun line() = View(context).apply { setBackgroundColor(Look.HAIR); layoutParams = LinearLayout.LayoutParams(-1, dp(1)).apply { marginStart = dp(18); marginEnd = dp(18) } }

    fun item(icon: Drawable?, name: String, note: String = "", right: View? = null, spoken: String = name, act: () -> Unit) = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(52)
        setPadding(dp(18), 0, dp(18), 0)
        background = context.press(null, 0f)
        if (icon != null) addView(android.widget.ImageView(context).apply { setImageDrawable(icon) }, LinearLayout.LayoutParams(dp(20), dp(20)).apply { marginEnd = dp(14) })
        addView(context.text(name), LinearLayout.LayoutParams(0, -2, 1f))
        if (note.isNotEmpty()) addView(context.text(note, 13f, Look.MUTED), LinearLayout.LayoutParams(-2, -2).apply { marginStart = dp(12) })
        if (right != null) addView(right, LinearLayout.LayoutParams(right.layoutParams?.width ?: -2, right.layoutParams?.height ?: -2).apply { marginStart = dp(14) })
        contentDescription = if (note.isEmpty()) spoken else "$spoken, $note"
        setOnClickListener { act() }
    }

    /** A question with a text, fields and buttons. The last button is the main one. */
    fun question(title: String, words: String, fields: List<EditText> = emptyList(), buttons: List<Pair<String, () -> Unit>>, closed: () -> Unit = {}) {
        val col = column()
        col.setPadding(dp(18), dp(18), dp(18), dp(6))
        col.addView(context.text(title, 16f, Look.TEXT, 500, oneLine = false))
        // A page can send a text without end.
        if (words.isNotEmpty()) col.addView(context.text(words.take(2000), 14f, Look.SOFT, oneLine = false), LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })
        for (f in fields) col.addView(f, LinearLayout.LayoutParams(-1, dp(48)).apply { topMargin = dp(10) })
        val row = LinearLayout(context).apply { gravity = Gravity.END }
        buttons.forEachIndexed { i, (name, act) ->
            val main = i == buttons.size - 1
            row.addView(context.text(name, 14f, if (main) Look.ACCENT else Look.SOFT, if (main) 500 else 400).apply {
                gravity = Gravity.CENTER; minWidth = dp(48); setPadding(dp(14), 0, dp(14), 0)
                background = context.press(null, dp(24f))
                setOnClickListener { close(true); act() }
            }, -2, dp(48))
        }
        col.addView(row, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6); marginEnd = -dp(10) })
        open(col, closed = closed)
        fields.firstOrNull()?.requestFocus()
    }

    fun field(hint: String, value: String = "", secret: Boolean = false) = EditText(context).apply {
        this.hint = hint
        setText(value)
        textSize = 15f
        typeface = Look.font(context, 400)
        setTextColor(Look.TEXT); setHintTextColor(Look.MUTED)
        background = round(0x12FFFFFF, dp(8f))
        setPadding(dp(14), 0, dp(14), 0)
        isSingleLine = true
        inputType = InputType.TYPE_CLASS_TEXT or if (secret) InputType.TYPE_TEXT_VARIATION_PASSWORD else 0
    }

    /** On or off, drawn as on the desktop. */
    class Switch(c: Context, on: Boolean) : View(c) {
        private var share = if (on) 1f else 0f
        var on = on
            set(v) {
                if (field == v) return
                field = v
                android.animation.ValueAnimator.ofFloat(share, if (v) 1f else 0f).apply { duration = Motion.CALM; interpolator = Motion.OUT; addUpdateListener { share = it.animatedValue as Float; invalidate() }; start() }
            }
        private val mix = android.animation.ArgbEvaluator()
        /** White, but dark on an accent that is nearly white itself (Void). */
        private val KNOB = if (android.graphics.Color.luminance(Look.ACCENT) > .75f) Look.BG else -1
        private val p = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
        init { layoutParams = ViewGroup.LayoutParams(dp(42), dp(24)) }
        override fun onDraw(canvas: android.graphics.Canvas) {
            p.color = mix.evaluate(share, 0x24FFFFFF, Look.ACCENT) as Int
            canvas.drawRoundRect(0f, 0f, width.toFloat(), height.toFloat(), dp(12f), dp(12f), p)
            p.color = mix.evaluate(share, -1, KNOB) as Int
            canvas.drawCircle(dp(12f) + (width - dp(24f)) * share, height / 2f, dp(9f), p)
        }
    }
}
