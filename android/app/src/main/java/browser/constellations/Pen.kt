package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.text.Editable
import android.text.InputType
import android.text.Layout
import android.text.Spanned
import android.text.TextPaint
import android.text.TextWatcher
import android.text.style.LeadingMarginSpan
import android.text.style.MetricAffectingSpan
import android.text.style.ReplacementSpan
import android.view.KeyEvent
import android.view.MotionEvent
import android.widget.EditText

/**
 * Where a note is written (H8). The text is Markdown and stays exactly that; only how it is drawn changes. Signs such as
 * `**` show in the line being written, boxes can be ticked, a picture stands where its line is.
 */
@SuppressLint("ViewConstructor", "AppCompatCustomView")
class Pen(c: Context, private val picture: (String) -> Bitmap?, private val link: (String) -> Unit) : EditText(c) {
    private interface Mine
    /** Everything that changes how words look. */
    private class Ink(val face: android.graphics.Typeface? = null, val size: Float = 1f, val colour: Int? = null, val slant: Boolean = false, val strike: Boolean = false, val line: Boolean = false, val ground: Int = 0) : MetricAffectingSpan(), Mine {
        override fun updateMeasureState(p: TextPaint) { if (face != null) p.typeface = face; if (size != 1f) p.textSize *= size; if (slant) p.textSkewX = -.2f }
        override fun updateDrawState(p: TextPaint) { updateMeasureState(p); colour?.let { p.color = it }; if (strike) p.isStrikeThruText = true; if (line) p.isUnderlineText = true; if (ground != 0) p.bgColor = ground }
    }
    /** A sign that is not shown now. */
    private class Gone : ReplacementSpan(), Mine {
        override fun getSize(p: Paint, t: CharSequence?, a: Int, b: Int, fm: Paint.FontMetricsInt?): Int { if (fm != null) p.getFontMetricsInt(fm); return 0 }
        override fun draw(c: Canvas, t: CharSequence?, a: Int, b: Int, x: Float, top: Int, y: Int, bottom: Int, p: Paint) = Unit
    }
    /** What stands for a whole sign or line. If only a part of its text is taken away, the rest goes too. */
    private abstract class Whole : ReplacementSpan(), Mine { var from = ""; fun of(s: String) = apply { from = s } }
    /** The dot or the box before an entry. */
    private inner class Point(val box: Boolean, val ticked: Boolean) : Whole() {
        override fun getSize(p: Paint, t: CharSequence?, a: Int, b: Int, fm: Paint.FontMetricsInt?): Int { if (fm != null) p.getFontMetricsInt(fm); return dp(if (box) 32 else 20) }
        override fun draw(c: Canvas, t: CharSequence?, a: Int, b: Int, x: Float, top: Int, y: Int, bottom: Int, p: Paint) {
            val q = Paint(Paint.ANTI_ALIAS_FLAG); val mid = y + (p.ascent() + p.descent()) / 2f
            if (!box) { q.color = Look.MUTED; c.drawCircle(x + dp(6f), mid, dp(2.5f), q); return }
            val r = dp(9.5f); val cx = x + dp(10.5f)
            q.style = if (ticked) Paint.Style.FILL else Paint.Style.STROKE; q.strokeWidth = dp(1.6f); q.color = if (ticked) Look.ACCENT else Look.MUTED
            c.drawRoundRect(cx - r, mid - r, cx + r, mid + r, dp(6f), dp(6f), q)
            if (!ticked) return
            q.style = Paint.Style.STROKE; q.strokeWidth = dp(2f); q.strokeCap = Paint.Cap.ROUND; q.strokeJoin = Paint.Join.ROUND; q.color = Look.ON_ACCENT
            c.drawPath(android.graphics.Path().apply { moveTo(cx - r * .45f, mid + r * .05f); lineTo(cx - r * .1f, mid + r * .4f); lineTo(cx + r * .5f, mid - r * .35f) }, q)
        }
    }
    private inner class Shown(val name: String, val words: String) : Whole() {
        private fun room() = (this@Pen.width - totalPaddingLeft - totalPaddingRight).coerceAtLeast(dp(80)).coerceAtMost(dp(560))
        private fun tall(w: Int) = picture(name)?.let { minOf(w * it.height / it.width.coerceAtLeast(1), resources.displayMetrics.heightPixels * 2 / 3) } ?: dp(96)
        override fun getSize(p: Paint, t: CharSequence?, a: Int, b: Int, fm: Paint.FontMetricsInt?): Int { val w = room(); if (fm != null) { fm.ascent = -tall(w) - dp(6); fm.top = fm.ascent; fm.descent = dp(6); fm.bottom = fm.descent }; return w }
        override fun draw(c: Canvas, t: CharSequence?, a: Int, b: Int, x: Float, top: Int, y: Int, bottom: Int, p: Paint) {
            val w = room(); val h = tall(w); val q = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG); val img = picture(name)
            val wide = if (img == null) w.toFloat() else minOf(w.toFloat(), h.toFloat() * img.width / img.height)
            val box = android.graphics.RectF(x, (y - h).toFloat(), x + wide, y.toFloat())
            if (img == null) { q.color = 0x12FFFFFF; c.drawRoundRect(box, dp(10f), dp(10f), q); q.color = Look.MUTED; q.textSize = dp(13f); c.drawText("Picture", x + dp(14f), y - h / 2f, q); return }
            q.shader = android.graphics.BitmapShader(img, android.graphics.Shader.TileMode.CLAMP, android.graphics.Shader.TileMode.CLAMP).apply { setLocalMatrix(android.graphics.Matrix().apply { setRectToRect(android.graphics.RectF(0f, 0f, img.width.toFloat(), img.height.toFloat()), box, android.graphics.Matrix.ScaleToFit.FILL) }) }
            c.drawRoundRect(box, dp(10f), dp(10f), q)
        }
    }
    /** Lines that go on below the words, not below the sign; a quotation has a stroke at its side. */
    private inner class Inset(val first: Int, val rest: Int, val stroke: Boolean) : LeadingMarginSpan, Mine {
        override fun getLeadingMargin(isFirst: Boolean) = if (isFirst) first else rest
        override fun drawLeadingMargin(c: Canvas, p: Paint, x: Int, dir: Int, top: Int, base: Int, bottom: Int, t: CharSequence?, a: Int, b: Int, isFirst: Boolean, l: Layout?) {
            if (!stroke) return
            val was = p.color; p.color = Look.accent(0x8C); c.drawRoundRect(x + dp(1f), top + dp(2f), x + dp(3.5f), bottom - dp(2f), dp(2f), dp(2f), p); p.color = was
        }
    }
    private class To(val url: String) : Mine

    /** One step of undo: at `at` stood `out`, and now stands `into`. */
    private class Step(var at: Int, var out: String, var into: String, var time: Long)
    private val back = ArrayList<Step>()
    private val forth = ArrayList<Step>()
    private var own = false
    private var out = ""; private var into = ""; private var at = 0
    private var here = -1
    var changed: () -> Unit = {}
    /** Only looked at, not written in. */
    var locked = false
        set(v) { field = v; isFocusable = !v; isFocusableInTouchMode = !v; isCursorVisible = !v }
    val canUndo get() = back.isNotEmpty()
    val canRedo get() = forth.isNotEmpty()

    init {
        background = null; gravity = android.view.Gravity.TOP
        textSize = 16.5f; typeface = Look.font(c, 400); setTextColor(Look.TEXT); setHintTextColor(Look.MUTED); setLineSpacing(0f, 1.28f)
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
        imeOptions = android.view.inputmethod.EditorInfo.IME_FLAG_NO_EXTRACT_UI or android.view.inputmethod.EditorInfo.IME_FLAG_NO_FULLSCREEN
        addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence, a: Int, n: Int, more: Int) { if (!own) { at = a; out = s.substring(a, a + n) } }
            override fun onTextChanged(s: CharSequence, a: Int, n: Int, more: Int) { if (!own) into = s.substring(a, a + more) }
            override fun afterTextChanged(s: Editable) { if (!own) took(s) }
        })
        androidx.core.view.ViewCompat.addAccessibilityAction(this, "Tick or untick this line") { _, _ -> !locked && tick(selectionStart.coerceAtLeast(0)) }
    }

    fun show(words: String) { own = true; setText(words); own = false; back.clear(); forth.clear(); here = -1; dress(0, text.length) }
    /** Draws it anew, as after a picture has come. */
    fun again() = dress(0, text.length)

    private fun start(a: Int) = text.lastIndexOf('\n', a - 1) + 1
    private fun end(a: Int) = text.indexOf('\n', a).let { if (it < 0) text.length else it }

    /** The person, the keyboard or a paste has changed the words. */
    private fun took(s: Editable) {
        // A keyboard that writes a word letter by letter replaces all of it each time.
        val same = out.commonPrefixWith(into).length; val tail = out.substring(same).commonSuffixWith(into.substring(same)).length
        at += same; out = out.substring(same, out.length - tail); into = into.substring(same, into.length - tail)
        if (out.isEmpty() && into.isEmpty()) return
        own = true
        if (out.isEmpty() && into == "\n") {
            val a = start(at); val on = goesOn(s.substring(a, at))
            if (on == null) { out = s.substring(a, at); into = ""; s.delete(a, at + 1); at = a } else if (on.isNotEmpty()) { s.insert(at + 1, on); into += on }
        } else if (into.isEmpty()) for (w in s.getSpans(at, at, Whole::class.java)) {
            // The sign or the picture goes as a whole.
            val a = s.getSpanStart(w); val b = s.getSpanEnd(w)
            if (a < 0 || b - a >= w.from.length || a > at || b < at) continue
            out = s.substring(a, at) + out + s.substring(at, b); s.delete(a, b); at = a
        }
        own = false
        note(at, out, into)
        dress(at, at + into.length, out)
        changed()
    }
    private fun note(at: Int, out: String, into: String) {
        val now = android.os.SystemClock.uptimeMillis(); val l = back.lastOrNull()
        forth.clear()
        if (l != null && now - l.time < 900 && '\n' !in out + into) {
            if (out.isEmpty() && l.at + l.into.length == at && l.into.isNotEmpty()) { l.into += into; l.time = now; return }
            if (into.isEmpty() && l.into.isEmpty() && at + out.length == l.at) { l.at = at; l.out = out + l.out; l.time = now; return }
        }
        back += Step(at, out, into, now)
        if (back.size > 300) back.removeAt(0)
    }
    /** A change of ours: one step, and the caret where it is told. */
    private fun change(a: Int, b: Int, words: String, from: Int = a + words.length, to: Int = from) {
        val was = text.substring(a, b)
        if (was != words) { settle(a, b, words); note(a, was, words); back.last().time = 0 }
        setSelection(from.coerceIn(0, text.length), to.coerceIn(0, text.length))
        changed()
    }
    private fun settle(a: Int, b: Int, words: String) {
        own = true
        android.view.inputmethod.BaseInputConnection.removeComposingSpans(text)
        val was = text.substring(a, b)
        text.replace(a, b, words)
        own = false
        dress(a, a + words.length, was)
        context.getSystemService(android.view.inputmethod.InputMethodManager::class.java).restartInput(this)
    }
    fun undo() { val s = back.removeLastOrNull() ?: return; settle(s.at, s.at + s.into.length, s.out); setSelection(s.at + s.out.length); s.time = 0; forth += s; changed() }
    fun redo() { val s = forth.removeLastOrNull() ?: return; settle(s.at, s.at + s.out.length, s.into); setSelection(s.at + s.into.length); s.time = 0; back += s; changed() }

    /** Gives every line of the selection this sign, or takes it away when all have it. */
    fun lines(sign: String) {
        if (locked) return
        requestFocus()
        val a = start(minOf(selectionStart, selectionEnd).coerceAtLeast(0)); val b = end(maxOf(selectionStart, selectionEnd).coerceAtLeast(0)); val one = selectionStart == selectionEnd; val right = b - selectionEnd
        val all = text.substring(a, b).split('\n')
        fun box(l: String) = Regex("^\\s*- \\[[ xX]] ").containsMatchIn(l)
        val off = all.all { l -> if (sign == "- [ ] ") box(l) else l.trimStart().startsWith(sign) && !(sign == "- " && box(l)) }
        val next = all.joinToString("\n") { l -> val m = PREFIX.find(l); (m?.groupValues?.get(1) ?: "") + (if (off) "" else sign) + l.substring(m?.value?.length ?: 0) }
        if (one) change(a, b, next, maxOf(a, a + next.length - right)) else change(a, b, next, a, a + next.length)
    }
    /** Puts a sign on both sides of the chosen words, or takes it off. */
    fun wrap(sign: String) {
        if (locked) return
        requestFocus()
        val a = minOf(selectionStart, selectionEnd).coerceAtLeast(0); val b = maxOf(selectionStart, selectionEnd).coerceAtLeast(0); val n = sign.length; val words = text.substring(a, b)
        if ('\n' in words) return
        if (a >= n && b + n <= text.length && text.substring(a - n, a) == sign && text.substring(b, b + n) == sign) change(a - n, b + n, words, a - n, b - n) else change(a, b, sign + words + sign, a + n, b + n)
    }
    fun tick(where: Int): Boolean {
        val a = start(where); val m = Regex("^(\\s*- \\[)([ xX])] ").find(text.substring(a, end(where))) ?: return false
        val i = a + m.groupValues[1].length
        val (x, y) = selectionStart.coerceAtLeast(0) to selectionEnd.coerceAtLeast(0)
        change(i, i + 1, if (m.groupValues[2] == " ") "x" else " ", x, y)
        announceForAccessibility(if (m.groupValues[2] == " ") "Ticked" else "Not ticked")
        return true
    }
    private fun indent(more: Boolean): Boolean {
        val a = start(selectionStart); val b = end(selectionEnd); val all = text.substring(a, b).split('\n')
        if (all.none { PREFIX.containsMatchIn(it) }) return false
        val next = all.joinToString("\n") { if (more) "  $it" else it.replace(Regex("^(\t| {1,2})"), "") }
        change(a, b, next, (selectionEnd + next.length - (b - a)).coerceAtLeast(a)); return true
    }
    /** A line of its own after the one with the caret. */
    fun addLine(line: String) { val e = end(selectionEnd.coerceAtLeast(0)); change(e, e, (if (e > 0 && text[e - 1] != '\n') "\n" else "") + line + "\n") }
    /** The address of the link the caret is in. */
    fun linkHere() = text.getSpans(selectionStart.coerceAtLeast(0), selectionEnd.coerceAtLeast(0), To::class.java).firstOrNull()?.url
    fun putLink(words: String, url: String) { val a = minOf(selectionStart, selectionEnd).coerceAtLeast(0); val b = maxOf(selectionStart, selectionEnd).coerceAtLeast(0); change(a, b, if (words.isBlank() || words == url) url else "[${words.replace('[', ' ').replace(']', ' ').replace('\n', ' ')}](${url.replace("(", "%28").replace(")", "%29").replace(" ", "%20")})") }
    val chosen get() = if (selectionStart < 0) "" else text.substring(minOf(selectionStart, selectionEnd), maxOf(selectionStart, selectionEnd))

    // --- How it is drawn

    private fun dress(from: Int, to: Int, gone: String = "") {
        val s = text
        // ``` opens or closes a part: all that follows may look different then.
        val all = "```" in gone || "```" in s.substring(start(from), end(to)) || s.getSpans(0, s.length, Mine::class.java).isEmpty()
        val a = if (all) 0 else start(from); val b = if (all) s.length else end(to)
        for (x in s.getSpans(a, b, Mine::class.java)) if (s.getSpanStart(x) >= a && s.getSpanEnd(x) <= b || s.getSpanStart(x) == s.getSpanEnd(x)) s.removeSpan(x)
        var code = a > 0 && s.substring(0, a).lineSequence().count { FENCE.containsMatchIn(it) } % 2 == 1
        var i = a
        while (i <= b) {
            val e = end(i).coerceAtMost(maxOf(b, i)); val l = s.substring(i, e); val fence = FENCE.containsMatchIn(l)
            if (l.isNotEmpty()) line(s, i, l, code || fence, fence)
            if (fence) code = !code
            i = e + 1
        }
    }
    private fun line(s: Editable, a: Int, l: String, code: Boolean, fence: Boolean) {
        fun put(x: Any, from: Int, to: Int) { if (to > from) s.setSpan(x, a + from, a + to, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
        val on = isFocused && here >= 0 && here == a
        fun sign(from: Int, to: Int) = put(if (on) Ink(colour = Look.MUTED) else Gone(), from, to)
        if (code) return put(Ink(face = android.graphics.Typeface.MONOSPACE, size = .86f, colour = if (fence) Look.MUTED else Look.SOFT, ground = 0x12FFFFFF), 0, l.length)
        ALONE.matchEntire(l)?.let { return put(Shown(it.groupValues[2], it.groupValues[1]).of(l), 0, l.length) }
        val m = PREFIX.find(l); val gap = m?.groupValues?.get(1)?.length ?: 0; val n = m?.value?.length ?: 0; val sg = m?.groupValues?.get(2) ?: ""
        val step = dp(20) * (gap / 2)
        when {
            sg.startsWith("#") -> { sign(0, n); put(Ink(face = Look.font(context, 600), size = floatArrayOf(1.5f, 1.28f, 1.12f)[(sg.length - 2).coerceIn(0, 2)], colour = Look.STRONG), n, l.length) }
            sg.startsWith("- [") -> { val done = sg[3] != ' '; if (gap > 0) put(Gone(), 0, gap); put(Point(true, done).of(sg), gap, n); put(Inset(step, step + dp(32), false), 0, l.length); if (done) put(Ink(colour = Look.MUTED, strike = true), n, l.length) }
            sg == "> " -> { put(Gone().takeIf { !on } ?: Ink(colour = Look.MUTED), 0, n); put(Inset(dp(16), dp(16), true), 0, l.length); put(Ink(colour = Look.SOFT), n, l.length) }
            sg.isNotEmpty() && !sg[0].isDigit() -> { if (gap > 0) put(Gone(), 0, gap); put(Point(false, false).of(sg), gap, n); put(Inset(step, step + dp(20), false), 0, l.length) }
            sg.isNotEmpty() -> { if (gap > 0) put(Gone(), 0, gap); put(Ink(colour = Look.MUTED), gap, n); put(Inset(step, step + dp(24), false), 0, l.length) }
        }
        for (x in INLINE.findAll(l, n)) {
            val g = x.groupValues; val f = x.range.first; val t = x.range.last + 1
            when {
                g[1].isNotEmpty() -> { val k = g[1].length; sign(f, f + k); sign(t - k, t); put(when (g[1]) { "**" -> Ink(face = Look.font(context, 600), colour = Look.STRONG); "*" -> Ink(slant = true); "~~" -> Ink(strike = true, colour = Look.MUTED); else -> Ink(face = android.graphics.Typeface.MONOSPACE, size = .88f, ground = 0x18FFFFFF) }, f + k, t - k) }
                g[3].isNotEmpty() -> { val w = f + 1 + g[3].length; sign(f, f + 1); put(Ink(colour = Look.ACCENT, line = true), f + 1, w); sign(w, t); put(To(g[4]), f, t) }
                else -> { put(Ink(colour = Look.ACCENT, line = true), f, t); put(To(g[5]), f, t) }
            }
        }
    }
    /** The line being written shows its signs, the one left hides them. */
    private fun move() {
        val now = if (isFocused && selectionStart >= 0) start(minOf(selectionStart, selectionEnd)) else -1
        if (now == here) return
        val was = here; here = now
        if (was in 0..text.length) dress(was, was)
        if (now >= 0) dress(now, now)
    }
    override fun onSelectionChanged(a: Int, b: Int) { super.onSelectionChanged(a, b); @Suppress("SENSELESS_COMPARISON") if (back != null && !own) move() } // called before this is made
    override fun onFocusChanged(on: Boolean, way: Int, from: android.graphics.Rect?) { super.onFocusChanged(on, way, from); move() }

    // --- Keys and fingers

    override fun onTextContextMenuItem(id: Int): Boolean = when (id) {
        android.R.id.undo -> { undo(); true }
        android.R.id.redo -> { redo(); true }
        // Only words: how they looked elsewhere is no Markdown. An address over chosen words makes them a link.
        android.R.id.paste -> {
            val clip = context.getSystemService(android.content.ClipboardManager::class.java).primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.text?.toString()?.trim()
            if (clip != null && chosen.isNotEmpty() && '\n' !in chosen && Regex("https?://\\S+").matches(clip)) { putLink(chosen, clip); true } else super.onTextContextMenuItem(android.R.id.pasteAsPlainText)
        }
        else -> super.onTextContextMenuItem(id)
    }
    override fun onKeyDown(code: Int, e: KeyEvent): Boolean {
        val ctrl = e.isCtrlPressed && !e.isAltPressed
        if (!locked) when {
            ctrl && code == KeyEvent.KEYCODE_Z -> { if (e.isShiftPressed) redo() else undo(); return true }
            ctrl && code == KeyEvent.KEYCODE_Y -> { redo(); return true }
            ctrl && code == KeyEvent.KEYCODE_B -> { wrap("**"); return true }
            ctrl && code == KeyEvent.KEYCODE_I -> { wrap("*"); return true }
            ctrl && code == KeyEvent.KEYCODE_ENTER -> { tick(selectionStart); return true }
            code == KeyEvent.KEYCODE_TAB && !ctrl && indent(!e.isShiftPressed) -> return true
        }
        return super.onKeyDown(code, e)
    }
    override fun onKeyShortcut(code: Int, e: KeyEvent) = if (code in intArrayOf(KeyEvent.KEYCODE_Z, KeyEvent.KEYCODE_Y)) onKeyDown(code, e) else super.onKeyShortcut(code, e)

    private var hit: (() -> Unit)? = null
    private var x0 = 0f; private var y0 = 0f
    @SuppressLint("ClickableViewAccessibility") // the boxes have an action of their own for TalkBack
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_DOWN) { x0 = e.x; y0 = e.y; hit = under(e.x, e.y); if (hit != null) return true }
        val h = hit ?: return super.onTouchEvent(e)
        if (Math.hypot((e.x - x0).toDouble(), (e.y - y0).toDouble()) > android.view.ViewConfiguration.get(context).scaledTouchSlop || e.actionMasked == MotionEvent.ACTION_CANCEL) hit = {}
        if (e.actionMasked == MotionEvent.ACTION_UP) { hit = null; h() }
        return true
    }
    /** What a finger there means, besides putting the caret. */
    private fun under(x: Float, y: Float): (() -> Unit)? {
        val l = layout ?: return null; val row = l.getLineForVertical((y - totalPaddingTop + scrollY).toInt())
        if (y - totalPaddingTop > l.height) return null
        val from = l.getLineStart(row); val inside = x - totalPaddingLeft
        val box = text.getSpans(from, l.getLineEnd(row), Point::class.java).firstOrNull { it.box && l.getLineForOffset(text.getSpanStart(it)) == row }
        if (box != null && !locked) { val left = l.getPrimaryHorizontal(text.getSpanStart(box)); if (inside > left - dp(12) && inside < left + dp(34)) { val a = text.getSpanStart(box); return { tick(a) } } }
        if (isFocused || inside > l.getLineRight(row) || inside < l.getLineLeft(row)) return null
        val o = getOffsetForPosition(x, y)
        return text.getSpans(o, o, To::class.java).firstOrNull()?.let { t -> { link(t.url) } }
    }

    companion object {
        private val PREFIX = Regex("^(\\s*)(- \\[[ xX]] |[-*+] |\\d{1,4}[.)] |> |#{1,3} )")
        private val ALONE = Regex("!\\[([^]]*)]\\(note:([0-9a-f]{16}\\.(?:png|jpg|webp))\\)\\s*")
        private val INLINE = Regex("(\\*\\*|~~|`|\\*)(?=\\S)([^\\n]*?\\S)\\1|\\[([^]\\n]{1,300})]\\((https?://[^\\s)]{1,2000})\\)|(https?://[^\\s<>\"')\\]]+)")
        private val FENCE = Regex("^\\s*```")
        /** What the line after `line` begins with; null when `line` is an entry without words, which ends the list. */
        fun goesOn(line: String): String? {
            val m = PREFIX.find(line) ?: return ""
            val sign = m.groupValues[2]
            if (sign.startsWith("#")) return ""
            if (m.value.length == line.length) return null
            return m.groupValues[1] + if (sign.startsWith("- [")) "- [ ] " else if (sign[0].isDigit()) sign.takeWhile { it.isDigit() }.let { "${it.toInt() + 1}${sign.substring(it.length)}" } else sign
        }
    }
}
