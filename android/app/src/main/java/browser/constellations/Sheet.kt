package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.drawable.Drawable
import android.text.Editable
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/** Whole-screen pages of the app itself: settings, history, bookmarks, passwords. One lies on the other; Back goes one down. */
@SuppressLint("ViewConstructor")
class Sheets(private val ui: MainActivity, private val changed: (Boolean) -> Unit) : FrameLayout(ui) {
    private class Leaf(val name: String, val fill: Sheet.() -> Unit, val gone: () -> Unit) { var view: View? = null; var foot: View? = null; var at = 0 }
    private val pile = ArrayList<Leaf>()
    private val pad = android.graphics.Rect()
    val isOpen get() = pile.isNotEmpty()
    fun has(name: String) = pile.any { it.name == name }
    val top get() = pile.lastOrNull()?.name

    init { setBackgroundColor(Look.BG); isClickable = true; visibility = INVISIBLE; alpha = 0f; tag = false; elevation = ui.dp(9f) /* over the trail, which has 8 */; addView(Sky(ui, 60, 5), LayoutParams(-1, -1)); accessibilityPaneTitle = "Page" }

    private var peeked: Pair<String, Sheet.() -> Unit>? = null
    private var peeking = false
    /** What the page that `act` opens would hold, without opening it. */
    fun peek(act: () -> Unit): Sheet {
        peeking = true
        try { act() } finally { peeking = false }
        return Sheet(ui, this).apply { orientation = LinearLayout.VERTICAL; peeked?.second?.invoke(this); peeked = null }
    }

    fun open(name: String, gone: () -> Unit = {}, fill: Sheet.() -> Unit) {
        if (peeking) { peeked = name to fill; return }
        pile.lastOrNull()?.let { l -> l.at = (l.view as ScrollView).scrollY; l.view?.visibility = GONE; l.foot?.visibility = GONE }
        val l = Leaf(name, fill, gone)
        pile += l
        put(l, true)
        if (pile.size == 1) { appear(true, dp(24f)); changed(true) }
        ui.player.cover(pile.size - 1)
    }

    override fun dispatchTouchEvent(e: android.view.MotionEvent) = finds(isOpen, e) && super.dispatchTouchEvent(e)

    private fun put(l: Leaf, coming: Boolean) {
        val col = Sheet(ui, this).apply { orientation = LinearLayout.VERTICAL }
        l.view?.let(::removeView); l.foot?.let(::removeView); l.foot = null
        val s = Scroll(context).apply { slimBar(); clipToPadding = false; setPadding(pad.left, pad.top, pad.right, pad.bottom); isFillViewport = true }
        s.addView(col, ViewGroup.LayoutParams(-1, -2))
        l.view = s
        addView(s, LayoutParams(-1, -1))
        accessibilityPaneTitle = l.name
        col.head(l.name)
        l.fill(col)
        s.post { s.scrollTo(0, l.at) }
        if (coming && Motion.on && pile.size > 1) { s.alpha = 0f; s.translationX = dp(24f); s.animate().alpha(1f).translationX(0f).setDuration(Motion.CALM).setInterpolator(Motion.OUT).start() }
    }

    /** A strip that stays at the lower edge, above the keyboard, while the page on top scrolls. */
    fun foot(v: View) {
        val l = pile.last()
        v.setBackgroundColor(Look.BG); v.isClickable = true
        l.foot = v; addView(v, LayoutParams(-1, -2, android.view.Gravity.BOTTOM))
        v.addOnLayoutChangeListener { _, _, top, _, bottom, _, was, _, end -> if (bottom - top != end - was) post { if (l.foot === v) inset(l) } }
    }
    private fun inset(l: Leaf) {
        // The pill is not there while a page is open, so the strip needs no room for it.
        val b = (pad.bottom - dp(32)).coerceAtLeast(0)
        l.view?.setPadding(pad.left, pad.top, pad.right, if (l.foot == null) pad.bottom else b + l.foot!!.height)
        l.foot?.let { f -> f.setPadding(pad.left, 0, pad.right, 0); (f.layoutParams as LayoutParams).let { if (it.bottomMargin != b) { it.bottomMargin = b; f.layoutParams = it } } }
    }

    /** To the end of the page on top; `near`: only for somebody who reads there already. */
    fun down(near: Boolean = false) {
        val s = pile.lastOrNull()?.view as? ScrollView ?: return
        val end = s.getChildAt(0).height + s.paddingBottom + s.paddingTop - s.height
        // Twice: a page drawn anew first goes to where it was.
        if (!near || end - s.scrollY < dp(200)) s.post { s.post { s.scrollTo(0, Int.MAX_VALUE / 2) } }
    }

    /** Draws the page on top anew, where it was scrolled to. */
    fun refresh() { pile.lastOrNull()?.let { l -> l.at = l.view?.scrollY ?: 0; put(l, false) } }

    fun back() {
        val l = pile.removeLastOrNull() ?: return
        ui.hideKeyboard()
        if (pile.isEmpty()) { appear(false, dp(24f)); val v = l.view; val f = l.foot; postDelayed({ removeView(v); removeView(f) }, Motion.QUICK + 20); changed(false) } else { removeView(l.view); removeView(l.foot); refresh(); pile.last().view?.visibility = VISIBLE }
        ui.player.uncover(pile.size)
        l.gone()
    }

    fun closeAll(to: Int = 0) { while (pile.size > to) back() }

    fun room(l: Int, t: Int, r: Int, b: Int) { pad.set(l, t, r, b); pile.forEach(::inset) }
}

/** Keeps one of its parts at the top while the rest goes by below it, where there is the height for it. */
private class Scroll(c: Context) : ScrollView(c) {
    var held: View? = null
    private fun holds() = held?.let { height > dp(560) || it.height < dp(72) } == true
    private fun place() { held?.let { h -> h.translationY = if (holds()) maxOf(0, scrollY - h.top).toFloat() else 0f; h.isActivated = h.translationY > 0f } }
    override fun onScrollChanged(l: Int, t: Int, oldl: Int, oldt: Int) { super.onScrollChanged(l, t, oldl, oldt); place() }
    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) { super.onLayout(changed, l, t, r, b); place() }
    // What is looked for must not end up under it.
    override fun computeScrollDeltaToGetChildRectOnScreen(rect: android.graphics.Rect): Int = super.computeScrollDeltaToGetChildRectOnScreen(if (holds()) android.graphics.Rect(rect).apply { top -= held!!.height } else rect)
}

/** What stands on such a page, from top to bottom. */
@SuppressLint("ViewConstructor")
class Sheet(private val ui: MainActivity, val sheets: Sheets) : LinearLayout(ui) {
    /** One setting: its name and words, the group it stands in, and what is drawn for it. */
    class Line(val name: String, val note: String, val group: String, vararg val views: View)
    val lines = ArrayList<Line>()
    private var inGroup = ""

    /** Stays at the top while the page goes by. */
    fun hold(v: View, height: Int, side: Int = dp(24), above: Int = dp(4), below: Int = dp(12)) {
        val under = android.graphics.Paint()
        val box = object : FrameLayout(ui) {
            // Up to the very top, also behind the phone's own signs there.
            override fun onDraw(c: android.graphics.Canvas) { if (isActivated) { under.color = Look.BG; c.drawRect(0f, -dp(300f), width.toFloat(), this.height.toFloat(), under) } }
            override fun dispatchSetActivated(on: Boolean) { super.dispatchSetActivated(on); invalidate() }
        }
        box.setWillNotDraw(false); box.outlineProvider = null; box.translationZ = dp(1f)
        box.setPadding(side, above, side, below)
        box.addView(v, FrameLayout.LayoutParams(-1, height, Gravity.CENTER))
        clipChildren = false
        addView(box, LayoutParams(-1, -2))
        post { (parent as? Scroll)?.let { it.clipChildren = false; it.held = box; it.requestLayout() } }
    }

    fun foot(v: View) = sheets.foot(v)

    /** Two fingers drawn apart (1) or together (-1) on it. */
    var pinched: ((Int) -> Unit)? = null
    private val pinch by lazy { android.view.ScaleGestureDetector(ui, object : android.view.ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScale(d: android.view.ScaleGestureDetector): Boolean { val by = if (d.scaleFactor > 1.25f) 1 else if (d.scaleFactor < .8f) -1 else return false; pinched?.invoke(by); return true }
    }) }
    override fun dispatchTouchEvent(e: android.view.MotionEvent): Boolean {
        if (pinched == null) return super.dispatchTouchEvent(e)
        pinch.onTouchEvent(e)
        // Taken even where nothing lies under the finger, or Android would not tell of the second one.
        if (e.pointerCount < 2) { super.dispatchTouchEvent(e); return true }
        // Nothing under the fingers takes this for a tap, and the page does not scroll meanwhile.
        parent.requestDisallowInterceptTouchEvent(true)
        val c = android.view.MotionEvent.obtain(e).apply { action = android.view.MotionEvent.ACTION_CANCEL }
        super.dispatchTouchEvent(c); c.recycle()
        return true
    }
    fun head(name: String) {
        addView(ui.button("Back", Icon(ui, Look.BACK, 20, Look.SOFT)) { sheets.back() }, LayoutParams(dp(48), dp(48)).apply { marginStart = dp(8); topMargin = dp(8) })
        addView(ui.text(name, 28f, Look.STRONG, 600).apply { letterSpacing = -.015f; setPadding(dp(24), dp(8), dp(24), dp(8)); isAccessibilityHeading = true })
    }

    fun words(text: CharSequence, size: Float = 14f, color: Int = Look.MUTED) = ui.text(text, size, color, oneLine = false).also { it.setPadding(dp(24), dp(4), dp(24), dp(10)); addView(it) }

    fun group(name: String) { inGroup = name; addView(ui.text(name, 14.5f, Look.STRONG, 600).apply { setPadding(dp(24), dp(22), dp(24), dp(4)); isAccessibilityHeading = true }) }

    /** A line with a name, words below it, and something at its right. */
    fun row(name: String, note: String = "", icon: Drawable? = null, right: View? = null, act: (() -> Unit)? = null, hold: (() -> Unit)? = null): LinearLayout {
        val r = LinearLayout(context).apply { gravity = Gravity.CENTER_VERTICAL; minimumHeight = dp(56); setPadding(dp(24), dp(10), dp(24), dp(10)) }
        if (icon != null) r.addView(android.widget.ImageView(context).apply { setImageDrawable(icon) }, LayoutParams(dp(20), dp(20)).apply { marginEnd = dp(16) })
        val col = LinearLayout(context).apply { orientation = VERTICAL }
        col.addView(ui.text(name, 15f, Look.TEXT, oneLine = false).apply { maxLines = 3; ellipsize = android.text.TextUtils.TruncateAt.END })
        if (note.isNotEmpty()) col.addView(ui.text(note, 13f, Look.MUTED, oneLine = false).apply { setPadding(0, dp(4), 0, 0) })
        r.addView(col, LayoutParams(0, -2, 1f))
        if (right != null) r.addView(right, LayoutParams(right.layoutParams?.width ?: -2, right.layoutParams?.height ?: -2).apply { marginStart = dp(16) })
        if (act != null) { r.background = ui.press(null, 0f); r.setOnClickListener { act() }; r.contentDescription = listOf(name, (right as? TextView)?.text ?: "", note).filter { it.isNotEmpty() }.joinToString(", ") }
        if (hold != null) r.setOnLongClickListener { hold(); true }
        addView(r)
        lines += Line(name, note, inGroup, r)
        return r
    }

    fun switch(name: String, note: String, on: Boolean, set: (Boolean) -> Unit) {
        val s = Cards.Switch(context, on)
        lateinit var r: View
        fun said() { r.contentDescription = "$name, ${if (s.on) "on" else "off"}, $note" }
        r = row(name, note, right = s, act = { s.on = !s.on; said(); set(s.on) })
        said()
    }

    /** One of several. Tapped, the choices come up in a card. */
    fun choice(name: String, note: String, options: List<Pair<String, String>>, now: String, set: (String) -> Unit) {
        row(name, note, right = ui.text(options.find { it.first == now }?.second ?: now, 14f, Look.ACCENT).apply { maxWidth = dp(150) }, act = { ui.choose(name, options, now) { set(it); sheets.refresh() } })
    }
    fun choice(name: String, note: String, options: Collection<String>, now: String, set: (String) -> Unit) = choice(name, note, options.map { it to it }, now, set)

    fun link(name: String, note: String = "", icon: String? = null, act: () -> Unit) = row(name, note, icon?.let { Icon(context, it, 20, Look.SOFT) }, ui.text("", 14f).apply { setCompoundDrawablesWithIntrinsicBounds(null, null, Icon(context, Look.FORWARD, 16, Look.MUTED), null) }, act)

    fun button(name: String, main: Boolean = false, act: () -> Unit) = ui.text(name, 14f, if (main) Look.ON_ACCENT else Look.ACCENT, 500).also { b ->
        b.gravity = Gravity.CENTER
        b.setPadding(dp(20), 0, dp(20), 0)
        b.background = ui.press(round(if (main) Look.ACCENT else 0x12FFFFFF, dp(24f)), dp(24f))
        b.setOnClickListener { act() }
        addView(b, LayoutParams(-2, dp(48)).apply { marginStart = dp(24); topMargin = dp(8); bottomMargin = dp(8) })
    }

    fun field(name: String, hint: String, value: String, secret: Boolean = false, lines: Int = 1, set: (String) -> Unit): EditText {
        if (name.isNotEmpty()) addView(ui.text(name, 13f, Look.MUTED).apply { setPadding(dp(24), dp(10), dp(24), dp(6)) })
        val f = ui.cards.field(hint, value, secret)
        f.contentDescription = name.ifEmpty { hint }
        if (lines > 1) { f.isSingleLine = false; f.minLines = lines; f.gravity = Gravity.TOP; f.setPadding(dp(14), dp(12), dp(14), dp(12)); f.inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_FLAG_MULTI_LINE or android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS }
        f.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, n: Int) = Unit
            override fun onTextChanged(s: CharSequence?, a: Int, b: Int, n: Int) = Unit
            override fun afterTextChanged(s: Editable) = set(s.toString())
        })
        addView(f, LayoutParams(-1, if (lines > 1) -2 else dp(48)).apply { marginStart = dp(24); marginEnd = dp(24); bottomMargin = dp(8) })
        if (name.isNotEmpty()) this.lines += Line(name, hint, inGroup, getChildAt(childCount - 2), f)
        return f
    }

    /** A part that can be filled anew by itself, such as what a search finds. */
    fun part(): Sheet = Sheet(ui, sheets).also { it.orientation = VERTICAL; addView(it, LayoutParams(-1, -2)) }

    fun colours(name: String, note: String, options: Map<String, Int>, now: String, set: (String) -> Unit) {
        row(name, note)
        val line = LinearLayout(context).apply { setPadding(dp(12), 0, dp(12), dp(8)) }
        for ((n, c) in options) line.addView(object : View(context) {
            private val p = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
            override fun onDraw(canvas: android.graphics.Canvas) {
                p.color = c; p.style = android.graphics.Paint.Style.FILL
                canvas.drawCircle(width / 2f, height / 2f, dp(11f), p)
                if (n == now) { p.style = android.graphics.Paint.Style.STROKE; p.strokeWidth = dp(2f); canvas.drawCircle(width / 2f, height / 2f, dp(15f), p) }
            }
        }.apply { contentDescription = if (n == now) "$n, chosen" else n; background = ui.press(null, dp(24f)); setOnClickListener { set(n) } }, dp(48), dp(48))
        addView(line)
        lines += lines.removeAt(lines.lastIndex).let { Line(it.name, it.note, it.group, *it.views, line) }
    }
}
