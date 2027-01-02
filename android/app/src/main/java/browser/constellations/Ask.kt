package browser.constellations

import android.graphics.Typeface
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.BackgroundColorSpan
import android.text.style.ForegroundColorSpan
import android.text.style.StyleSpan
import android.text.style.TypefaceSpan
import android.view.Gravity
import android.view.View
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView

// Asking your AI: an answer in a card above the bar, and the whole conversation on a page.

/** The conversation in front: one for your tabs, which is kept (`Chats`), and one for private tabs, which never is. */
class Talk private constructor(val private: Boolean) {
    val words = ArrayList<Said>()
    /** What goes along with the next question. */
    val pieces = ArrayList<Piece>()
    var id = ""; var title = ""; var run: Ai.Run? = null; var waiting = false
    /** The question that is being changed, and what the next one makes: "" an answer, or a picture or film. */
    var edit = -1; var make = ""; var draft = ""
    fun clear() { run?.stop(); run = null; words.clear(); pieces.clear(); id = ""; title = ""; waiting = false; edit = -1; draft = "" }
    fun take(c: Chat) { clear(); id = c.id; title = c.title; words += c.words }
    fun keep(ui: MainActivity) {
        if (private || words.isEmpty()) return
        if (id.isEmpty()) { id = Notes.newId(); title = Chats.title(words[0].text) }
        val all = Chats.of(ui)
        all.save(Chat(id, title, System.currentTimeMillis(), all.all[id]?.pinned == true, words.toList()))
    }
    companion object { val plain = Talk(false); val shut = Talk(true) }
}
private val MainActivity.talk get() = if (tabs.active.private) Talk.shut else Talk.plain

/** **Bold**, `code`, lists and headings; everything else as it is. */
fun rich(text: String, sources: List<Ai.Source> = emptyList(), visit: (String) -> Unit = {}): CharSequence {
    val out = SpannableStringBuilder()
    fun put(s: String, vararg spans: Any) { val a = out.length; out.append(s); for (x in spans) out.setSpan(x, a, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
    var code = false
    for ((i, l) in text.trim().lines().withIndex()) {
        if (l.trimStart().startsWith("```")) { code = !code; continue }
        if (i > 0 && out.isNotEmpty()) out.append('\n')
        if (code) { put(l, TypefaceSpan("monospace")); continue }
        val head = Regex("^#{1,4} (.*)").find(l)
        if (head != null) { put(head.groupValues[1].replace("**", ""), StyleSpan(Typeface.BOLD), ForegroundColorSpan(Look.STRONG)); continue }
        val line = l.replace(Regex("^(\\s*)[*-] "), "$1• ")
        var at = 0
        for (m in Regex("\\*\\*(.+?)\\*\\*|`([^`]+)`").findAll(line)) {
            out.append(line, at, m.range.first)
            if (m.groupValues[1].isNotEmpty()) put(m.groupValues[1], StyleSpan(Typeface.BOLD), ForegroundColorSpan(Look.STRONG)) else put(m.groupValues[2], TypefaceSpan("monospace"), BackgroundColorSpan(0x14FFFFFF))
            at = m.range.last + 1
        }
        out.append(line, at, line.length)
    }
    // The numbers behind sentences, [2] or [1, 3], lead to those sources.
    for (m in Regex("\\[(\\d{1,2}(?:\\s*,\\s*\\d{1,2})*)]").findAll(out.toString()).toList()) for (n in Regex("\\d+").findAll(m.value)) {
        val to = sources.getOrNull(n.value.toInt() - 1)?.url ?: continue; val a = m.range.first + n.range.first
        out.setSpan(object : android.text.style.ClickableSpan() { override fun onClick(v: View) = visit(to); override fun updateDrawState(p: android.text.TextPaint) { p.color = Look.ACCENT } }, a, a + n.value.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    }
    return out
}

/** The sources under an answer, by number; those it names come first. */
private fun MainActivity.sources(row: LinearLayout, all: List<Ai.Source>, text: String = "") {
    row.removeAllViews()
    val named = Regex("\\[([\\d, ]+)]").findAll(text).flatMap { it.groupValues[1].split(',') }.mapNotNull { it.trim().toIntOrNull() }.toSet()
    all.withIndex().sortedBy { (i, _) -> i + 1 !in named }.take(if (named.isEmpty()) 8 else maxOf(8, named.size)).forEach { (i, s) ->
        val name = SpannableStringBuilder("${i + 1}  ${s.title.ifBlank { Address.site(s.url) }.take(28)}").apply { setSpan(ForegroundColorSpan(Look.ACCENT), 0, "${i + 1}".length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
        row.addView(text(name, 13f, Look.SOFT).apply {
            gravity = Gravity.CENTER; setPadding(dp(12), 0, dp(12), 0); background = press(round(0x12FFFFFF, dp(8f)), dp(8f)); contentDescription = "Source ${i + 1}: ${s.title}"
            setOnClickListener { cards.close(true); visit(s.url) }
        }, LinearLayout.LayoutParams(-2, dp(48)).apply { marginEnd = dp(8) })
    }
}

/** What is shown while an answer comes. */
private class Shown(val say: (CharSequence) -> Unit, val step: (String) -> Unit, val sources: (List<Ai.Source>) -> Unit, val ask: (String, ((Boolean) -> Unit)?) -> Unit, val end: (String?) -> Unit)

/** Answers the last question of a conversation. `before`: the answer it replaces; it comes back when there is no new one. */
private fun MainActivity.run(t: Talk, show: Shown, before: Said? = null) {
    val run = Ai.Run().also { t.run?.stop(); t.run = it }
    val words = t.words.toList(); val all = Chats.of(this); val make = t.make
    val sources = ArrayList<Ai.Source>(); val used = LinkedHashSet<String>(); var last = ""
    fun mine(f: () -> Unit) = Net.main { if (t.run === run && !isDestroyed) f() }
    val hear = Ai.Hear({ x -> mine { last = x; show.say(rich(x)) } }, { x -> mine { show.step(x) } }, { x -> mine { sources += x; show.sources(sources) } }, { x -> mine { used += x } },
        { u -> mine { val n = tabs.add(u, tabs.active.takeIf { !it.isHome }); changed(n) } }, { q, answer -> mine { show.ask(q) { yes -> show.ask("", null); answer(yes) } } })
    Net.aside({
        if (make.isEmpty()) Ai.answer(words, run, hear) { all.bytes(it) } to null
        else {
            val film = make == "video"; hear.step(if (film) "Beginning the film" else "Making the picture"); hear.used(Prefs.aiModel)
            val b = if (film) Ai.film(words.last().text, run, hear.step) else Ai.picture(words.last().text, run)
            val end = when { film -> "mp4"; b.size > 3 && b[0] == 0xFF.toByte() -> "jpg"; b.size > 12 && String(b, 8, 4) == "WEBP" -> "webp"; else -> "png" }
            "" to Piece(make, if (film) "Film" else "Picture", file = "${Notes.newId()}.$end", bytes = b)
        }
    }) { r ->
        if (t.run !== run) return@aside
        t.run = null
        if (isDestroyed) return@aside
        show.ask("", null)
        // What came before it was stopped, or the connection broke, is kept.
        val (text, made) = r.getOrNull() ?: (last to null)
        // Half a new answer does not take the place of a whole old one.
        val got = (text.isNotBlank() || made != null) && (before == null || r.isSuccess && !run.stopped)
        if (got) t.words += Said("assistant", text, listOfNotNull(made), sources.toList(), used.toList()) else before?.let { t.words += it }
        t.keep(this)
        if (made != null && !t.private) made.bytes = made.bytes.takeIf { made.kind == "image" }
        show.end(if (got) null else if (run.stopped) "Stopped" else (r.exceptionOrNull() as? Ai.Trouble)?.message ?: if (r.isSuccess) "There was no answer." else "Something went wrong.")
        Net.aside({ Ai.look() }) { if (sheets.top == "Ask") gauge?.invoke() }
    }
}
/** Draws what stands above the field of the page for questions anew. */
private var gauge: (() -> Unit)? = null

/** The question whether a tool may be used, with everything it is given, in the conversation itself. */
private fun MainActivity.allow(box: LinearLayout, words: String, answer: ((Boolean) -> Unit)?) {
    box.removeAllViews()
    if (answer == null) return
    val col = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; background = round(0x14FFFFFF, dp(18f)); setPadding(dp(16), dp(14), dp(16), dp(6)); accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_ASSERTIVE }
    col.addView(text(words.substringBefore('\n'), 15f, Look.STRONG, 500, oneLine = false))
    if ('\n' in words) col.addView(text(words.substringAfter('\n'), 14f, Look.SOFT, oneLine = false).apply { setPadding(0, dp(8), 0, dp(4)) })
    val row = LinearLayout(this).apply { gravity = Gravity.END }
    for ((n, yes) in listOf("No" to false, "Yes, do it" to true)) row.addView(text(n, 14f, if (yes) Look.ACCENT else Look.SOFT, if (yes) 500 else 400).apply { gravity = Gravity.CENTER; setPadding(dp(16), 0, dp(16), 0); background = press(null, dp(24f)); setOnClickListener { answer(yes) } }, -2, dp(48))
    col.addView(row)
    box.addView(col, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })
}

/** An answer in a card above the bar. */
fun MainActivity.ask(question: String) {
    val t = talk
    t.clear(); t.make = ""
    t.words += Said("user", question)
    t.keep(this)
    val col = cards.column().apply { setPadding(dp(20), dp(10), dp(8), dp(10)) }
    val head = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
    head.addView(text(question, 13.5f, Look.MUTED, oneLine = false).apply { maxLines = 2 }, LinearLayout.LayoutParams(0, -2, 1f))
    head.addView(button("Close", Icon(this, Look.CLOSE, 18, Look.SOFT)) { cards.close() }, LinearLayout.LayoutParams(dp(48), dp(48)))
    col.addView(head)
    val answer = text("One moment…", 15.5f, Look.MUTED, oneLine = false).apply { setPadding(0, dp(2), dp(12), dp(10)); setTextIsSelectable(true); accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE }
    col.addView(answer)
    val may = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(0, 0, dp(12), 0) }; col.addView(may)
    val row = LinearLayout(this)
    col.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(row) })
    val foot = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
    foot.addView(text("Answered by ${Ai.name}", 12.5f, Look.MUTED), LinearLayout.LayoutParams(0, -2, 1f))
    val go = text("Stop", 14f, Look.ACCENT, 500).apply { gravity = Gravity.CENTER; setPadding(dp(14), 0, dp(14), 0); background = press(null, dp(24f)); setOnClickListener { t.run?.stop() } }
    foot.addView(go, LinearLayout.LayoutParams(-2, dp(48)))
    col.addView(foot)
    cards.open(col) { t.run?.stop() }
    run(t, Shown({ answer.setTextColor(Look.TEXT); answer.text = it }, { answer.text = it }, { sources(row, it) }, { q, a -> allow(may, q, a) }, { bad ->
        if (bad != null) { answer.setTextColor(Look.SOFT); answer.text = bad } else t.words.last().let { w -> answer.setTextColor(Look.TEXT); answer.text = rich(w.text, w.sources) { cards.close(true); visit(it) }; answer.movementMethod = android.text.method.LinkMovementMethod.getInstance(); sources(row, w.sources, w.text) }
        go.text = "Continue"
        go.setOnClickListener { cards.close(true); askPage() }
    }))
}

/** The page in front, as text, for a question about it. */
@androidx.annotation.OptIn(org.mozilla.geckoview.ExperimentalGeckoViewApi::class)
private fun MainActivity.pageText(then: (Pair<String, String>) -> Unit) {
    val t = tabs.active
    val s = t.session ?: return
    s.sessionPageExtractor.pageContent.accept({ words ->
        if (t !== tabs.active) return@accept
        if (words.isNullOrBlank()) say("This page has no text to read") else then("${t.name} (${t.url})" to words)
    }, { say("This page can’t be read") })
}
private fun page(p: Pair<String, String>) = Piece("page", p.first, p.second.take(12_000))
fun MainActivity.askAboutPage() = pageText { talk.clear(); talk.pieces += page(it); askPage() }

/** What to begin with. The second: whether the page in front goes along. */
private val BEGIN = listOf("Summarise the page I have open" to true, "Look up today’s top tech news" to false, "Explain how a browser shows a page, in simple steps" to false, "Suggest a good pasta recipe" to false)

/** The conversation. It begins with one thing to look at, the field in the middle; later the field stands at the lower edge. */
fun MainActivity.askPage(): Unit = sheets.open("Ask", { Talk.plain.run?.stop(); Talk.shut.run?.stop(); gauge = null }) {
    if (!Ai.on) { words("Set up your own model, a key or your Odysseus server first. The browser works fully without."); link("AI settings", "", Look.TUNE) { aiSettings() }; return@open }
    val t = talk
    val name = getChildAt(1); val back = getChildAt(0); removeAllViews()
    val top = LinearLayout(context).apply { gravity = Gravity.CENTER_VERTICAL }
    val waiting = t.waiting; t.waiting = false
    val fresh = t.words.isEmpty()
    top.addView(back, dp(48), dp(48)); top.addView(View(context), LinearLayout.LayoutParams(0, 1, 1f))
    top.addView(button("More", Icon(context, Look.MORE, 20, Look.SOFT)) { askMore() }, dp(48), dp(48))
    addView(top, LinearLayout.LayoutParams(-1, dp(48)).apply { marginStart = dp(8); marginEnd = dp(8); topMargin = dp(8) })
    if (fresh) {
        addView(View(context), LinearLayout.LayoutParams(1, 0, 2f))
        addView(android.widget.ImageView(context).apply { setImageDrawable(star(34)) }, LinearLayout.LayoutParams(-1, dp(40)))
        (name as TextView).apply { text = greeting(); gravity = Gravity.CENTER; setPadding(dp(24), dp(14), dp(24), dp(22)) }
        addView(name)
    }
    t.words.forEachIndexed { i, w -> if (w.role == "user") said(t, i) else answered(t, i, words(rich(w.text, w.sources, ::visit), 15.5f, Look.TEXT)) }
    val coming = part()
    if (!fresh) words(if (t.private) "Answers come from ${Ai.name} and can be wrong. This conversation is private: it is never saved, and gone with your last private tab." else "Answers come from ${Ai.name} and can be wrong. This conversation is kept on this phone only.", 12.5f)

    // The field, with what the assistant sees above it.
    val box = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL; background = round(Look.SURFACE, dp(20f)); setPadding(dp(6), dp(4), dp(6), dp(4)) }
    val chips = LinearLayout(context).apply { setPadding(dp(6), dp(6), dp(6), 0) }; val line = HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false; addView(chips) }
    box.addView(line)
    val f = cards.field(if (fresh) "Ask anything" else "Ask on").apply {
        contentDescription = hint; background = null; isSingleLine = false; maxLines = 6; gravity = Gravity.CENTER_VERTICAL; setPadding(dp(12), dp(12), dp(4), dp(12))
        inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_FLAG_MULTI_LINE or android.text.InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or android.text.InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
        if (fresh) textSize = 16.5f
        // What was typed stays when the page is drawn anew.
        setText(t.draft); setSelection(t.draft.length)
        addTextChangedListener(object : android.text.TextWatcher { override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, n: Int) = Unit; override fun onTextChanged(s: CharSequence?, a: Int, b: Int, n: Int) = Unit; override fun afterTextChanged(s: android.text.Editable) { t.draft = s.toString() } })
    }
    fun chip(words: String, spoken: String, icon: String? = null, color: Int = Look.SOFT, cross: Boolean = true, chosen: Boolean = false, act: () -> Unit) = chips.addView(text(words, 13f, color).apply {
        gravity = Gravity.CENTER_VERTICAL; maxWidth = dp(240); setPadding(dp(12), 0, dp(12), 0); background = press(round(if (chosen) Look.accent(0x24) else 0x12FFFFFF, dp(16f)), dp(16f)); compoundDrawablePadding = dp(8)
        setCompoundDrawablesWithIntrinsicBounds(icon?.let { Icon(context, it, 15, color) }, null, if (cross) Icon(context, Look.CLOSE, 13, Look.MUTED) else null, null)
        contentDescription = spoken; isSelected = chosen; setOnClickListener { act() }
    }, LinearLayout.LayoutParams(-2, dp(48)).apply { marginEnd = dp(6) })
    fun fill() {
        chips.removeAllViews()
        val makes = listOf("" to "Answer", "image" to "Picture", "video" to "Film").filter { (k, _) -> k.ifEmpty { "text" } in Ai.can.makes }
        val tabs = if (makes.size > 1 || makes.singleOrNull()?.first?.isNotEmpty() == true) makes else emptyList()
        if (tabs.none { it.first == t.make }) t.make = tabs.firstOrNull()?.first ?: ""
        for ((k, n) in tabs) chip(n, if (k == t.make) "$n, chosen" else n, null, if (k == t.make) Look.ACCENT else Look.SOFT, false, k == t.make) { t.make = k; fill() }
        f.hint = when (t.make) { "image" -> "Describe the picture"; "video" -> "Describe the film"; else -> if (fresh) "Ask anything" else "Ask on" }; f.contentDescription = f.hint
        if (t.edit >= 0) chip("Changing a question", "You are changing a question. What came after it goes. Leave it as it was", Look.PEN, Look.ACCENT) { t.edit = -1; t.pieces.clear(); f.setText(""); fill() }
        // What is made from words alone sees nothing else.
        if (t.make.isEmpty()) {
            for (p in t.pieces.toList()) chip(p.name, "${p.name} goes along. Take it away", sign(p), Look.ACCENT) { t.pieces.remove(p); fill() }
            val seen = t.words.flatMap { w -> if (w.role == "user") w.pieces.filter { it.seen } else emptyList() }
            for (p in seen.takeLast(4)) chip(p.name, "It sees ${p.name}. Take it out", sign(p)) { p.seen = false; t.keep(this@askPage); fill() }
            if (!fresh) { val n = Ai.full(t.words, t.pieces); val most = Ai.can.context
                val w = if (most != null) "${(n * 100 / most).coerceAtMost(100)} % full" else "${short(n)} tokens"
                chip(w, "What the assistant sees: $w", Look.EYE, if (most != null && n > most * .6) Look.ACCENT else Look.MUTED, false) { seesCard(t) } }
        }
        line.visibility = if (chips.childCount == 0) View.GONE else View.VISIBLE
    }
    gauge = ::fill; fill()
    Net.aside({ Ai.look() }) { if (sheets.top == "Ask" && isAttachedToWindow) fill() }

    val b = button("Ask", Icon(context, Look.UP, 20, Look.ON_ACCENT)) { }
    b.background = press(round(Look.ACCENT, dp(24f)), dp(24f))
    fun go(before: Said? = null) {
        val a = coming.words("One moment…", 15.5f).apply { accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE; setPadding(dp(24), dp(4), dp(24), dp(10)) }
        val may = coming.part().apply { setPadding(dp(20), 0, dp(20), 0) }
        val line = HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false }; val row = LinearLayout(context).apply { setPadding(dp(24), 0, dp(24), 0) }; line.addView(row); coming.addView(line)
        b.contentDescription = "Stop"; b.setImageDrawable(Icon(context, Look.HALT, 20, Look.ON_ACCENT))
        sheets.down()
        run(t, Shown({ a.setTextColor(Look.TEXT); a.text = it; sheets.down(true) }, { a.text = it }, { sources(row, it) }, { q, r -> allow(may, q, r); if (r != null) sheets.down() }, { bad ->
            b.contentDescription = "Ask"; b.setImageDrawable(Icon(context, Look.UP, 20, Look.ON_ACCENT))
            coming.removeView(line); coming.removeView(may)
            if (bad != null && before != null) { say(bad); sheets.refresh() }
            else if (bad == null) coming.answered(t, t.words.lastIndex, a.apply { text = t.words.last().let { w -> rich(w.text, w.sources, ::visit) } })
            else { a.setTextColor(Look.SOFT); a.text = bad; coming.button("Try again") { if (t.run == null) { t.waiting = true; sheets.refresh(); sheets.down() } } }
            fill(); sheets.down(true)
        }), before)
    }
    fun ask(q: String) {
        if (q.isBlank() || t.run != null) return
        hideKeyboard()
        if (t.edit in t.words.indices) while (t.words.size > t.edit) t.words.removeAt(t.edit)
        else if (t.words.lastOrNull()?.role == "user") t.words.removeAt(t.words.lastIndex) // one that was never answered
        t.edit = -1
        t.words += Said("user", q.trim(), if (t.make.isEmpty()) t.pieces.toList() else emptyList()); t.pieces.clear(); t.draft = ""
        t.keep(this@askPage)
        // From the start the field goes down to its place, and the conversation begins above it.
        t.waiting = true; sheets.refresh(); sheets.down()
    }
    b.setOnClickListener { if (t.run != null) t.run?.stop() else ask(f.text.toString()) }
    box.addView(LinearLayout(context).apply { gravity = Gravity.BOTTOM; addView(f, LinearLayout.LayoutParams(0, -2, 1f)); addView(b, LinearLayout.LayoutParams(dp(48), dp(48))) })
    if (fresh) {
        addView(box, LinearLayout.LayoutParams(-1, -2).apply { marginStart = dp(20); marginEnd = dp(20) })
        val begin = part().apply { setPadding(0, dp(14), 0, 0) }
        fun there() = tabs.active.let { !it.isHome && it.session != null }
        BEGIN.forEachIndexed { i, (q, page) -> if (!page || t.pieces.any { it.kind == "page" } || there()) begin.addView(text(q, 14.5f, Look.SOFT, oneLine = false).apply {
            gravity = Gravity.CENTER_VERTICAL; minHeight = dp(48); setPadding(dp(60), dp(8), dp(24), dp(8)); background = press(Bead(this, false, begin.childCount == 0, i == BEGIN.size - 1, 24f), 0f)
            setOnClickListener { t.make = ""; if (page && t.pieces.none { it.kind == "page" }) pageText { t.pieces += page(it); ask(q) } else ask(q) }
        }) }
        addView(View(context), LinearLayout.LayoutParams(1, 0, 3f))
        f.requestFocus()
    } else {
        foot(LinearLayout(context).apply { addView(box, LinearLayout.LayoutParams(-1, -2).apply { setMargins(dp(12), dp(4), dp(12), dp(12)) }) })
        if (waiting && t.run == null) { val old = again.also { again = null }; post { go(old) } }
        else if (t.run == null && t.words.last().role == "user") coming.button("Ask again") { t.waiting = true; sheets.refresh(); sheets.down() }
        else sheets.down()
        if (t.edit >= 0) f.requestFocus()
    }
}
/** The answer that a new one is to replace. */
private var again: Said? = null

private fun short(n: Long) = if (n < 1000) "$n" else if (n < 10_000) "${n / 1000}.${n % 1000 / 100}k" else "${n / 1000}k"
private fun sign(p: Piece) = when (p.kind) { "image" -> Look.PICTURE; "audio" -> Look.MUSIC; "video" -> Look.VIDEO; "page" -> Look.GLOBE; else -> Look.PAGE }

/** What you have asked, at the right. Touched, it says what can be done with it. */
private fun Sheet.said(t: Talk, i: Int) { val w = t.words[i]; val ui = context as MainActivity
    w.pieces.filter { it.kind == "image" }.forEach { picture(it, Gravity.END) }
    val names = w.pieces.filter { it.kind != "image" }.joinToString("\n") { it.name }
    words(if (names.isEmpty()) w.text else SpannableStringBuilder("$names\n${w.text}").apply { setSpan(ForegroundColorSpan(Look.MUTED), 0, names.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE); setSpan(android.text.style.RelativeSizeSpan(.85f), 0, names.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }, 15.5f, Look.TEXT).apply {
        background = ui.press(round(0x14FFFFFF, dp(18f)), dp(18f)); setPadding(dp(16), dp(10), dp(16), dp(10)); minHeight = dp(48); gravity = Gravity.CENTER_VERTICAL
        layoutParams = LinearLayout.LayoutParams(-2, -2).apply { gravity = Gravity.END; setMargins(dp(64), dp(14), dp(20), dp(12)) }
        setOnClickListener {
            if (t.run != null) return@setOnClickListener
            val col = ui.cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
            fun item(icon: String, name: String, note: String = "", act: () -> Unit) = col.addView(ui.cards.item(Icon(ui, icon, 20, Look.SOFT), name, note) { ui.cards.close(true); act() })
            item(Look.PEN, "Change it", "What came after it goes") { t.edit = i; t.pieces.clear(); t.pieces += w.pieces; t.draft = w.text; sheets.refresh() }
            item(Look.COPY, "Copy") { ui.copy(w.text, t.private) }
            ui.cards.open(col)
        }
    }
}

/** A picture in the conversation. */
private fun Sheet.picture(p: Piece, side: Int = Gravity.START) { val ui = context as MainActivity
    val v = android.widget.ImageView(context).apply { contentDescription = p.name; adjustViewBounds = true; maxHeight = dp(280); scaleType = android.widget.ImageView.ScaleType.FIT_CENTER; clipToOutline = true; background = round(0x12FFFFFF, dp(12f)) }
    addView(v, LinearLayout.LayoutParams(-2, -2).apply { gravity = side; setMargins(dp(24), dp(8), dp(24), dp(4)) })
    Net.aside({ Chats.of(ui).bytes(p)?.let(::smallPicture) }) { r -> r.getOrNull()?.let(v::setImageBitmap) ?: run { v.visibility = View.GONE } }
}

/** What stands under an answer: what it used, its sources, and what can be done with it. */
private fun Sheet.answered(t: Talk, i: Int, view: TextView) { val w = t.words[i]; val ui = context as MainActivity
    view.setTextIsSelectable(true); view.movementMethod = android.text.method.LinkMovementMethod.getInstance(); view.setTextColor(Look.TEXT); view.setPadding(dp(24), dp(4), dp(24), dp(6))
    view.visibility = if (w.text.isBlank()) View.GONE else View.VISIBLE
    val made = w.pieces.firstOrNull()
    if (made?.kind == "image") picture(made)
    if (w.tools.isNotEmpty()) words("Used ${w.tools.joinToString(", ")}", 12.5f)
    if (w.sources.isNotEmpty()) { val row = LinearLayout(context).apply { setPadding(dp(24), dp(4), dp(24), 0) }; addView(HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false; addView(row) }); ui.sources(row, w.sources, w.text) }
    val acts = LinearLayout(context).apply { setPadding(dp(10), 0, dp(10), dp(6)) }
    fun act(icon: String, name: String, does: () -> Unit) = acts.addView(ui.button(name, Icon(context, icon, 18, Look.MUTED)) { if (t.run == null) does() }, LinearLayout.LayoutParams(dp(48), dp(48)))
    if (made != null) act(Look.SAVE, "Save it") { Net.aside({ Chats.of(ui).bytes(made) }) { r -> r.getOrNull()?.let { b -> ui.saveAs("${made.name}.${made.file.substringAfterLast('.')}", when (made.kind) { "video" -> "video/mp4"; else -> "image/${made.file.substringAfterLast('.').replace("jpg", "jpeg")}" }) { it.write(b) } } ?: ui.say("It is no longer there") } }
    if (w.text.isNotBlank()) act(Look.COPY, "Copy the answer") { ui.copy(w.text, t.private) }
    if (i == t.words.lastIndex && i > 0) act(Look.AGAIN, "Ask again") { t.make = made?.kind ?: ""; again = t.words.removeAt(t.words.lastIndex); t.waiting = true; sheets.refresh(); sheets.down() }
    if (!t.private) act(Look.BRANCH, "Go on from here in a new conversation") { val from = t.words.take(i + 1).map { x -> Said(x.role, x.text, x.pieces.map { Piece(it.kind, it.name, it.text, it.file, it.bytes, it.seen) }, x.sources, x.tools) }; val n = "${t.title.take(60)} (branch)"
        t.clear(); t.id = Notes.newId(); t.title = n; t.words += from; t.keep(ui); sheets.refresh(); sheets.down(); ui.say("A new conversation from here") }
    addView(acts)
}

/** What the assistant sees, how full that is, and the switches for each part. */
private fun MainActivity.seesCard(t: Talk) {
    val col = cards.column().apply { setPadding(0, dp(14), 0, dp(6)) }
    fun words(s: String, size: Float, color: Int, weight: Int = 400) = col.addView(text(s, size, color, weight, oneLine = false).apply { setPadding(dp(18), dp(2), dp(18), dp(8)) })
    val n = Ai.full(t.words, t.pieces); val most = Ai.can.context
    words("What the assistant sees", 16f, Look.TEXT, 500)
    words(if (most == null) "This conversation takes about ${short(n)} tokens. The model doesn’t say how many fit." else "This conversation takes about ${short(n)} of ${short(most)} tokens." + if (n > most * .6) " Soon the oldest messages are left out. A new conversation starts empty." else "", 14f, Look.SOFT)
    if (most != null) col.addView(android.widget.FrameLayout(this).apply { background = round(0x1FFFFFFF, dp(2f)); val share = (n.toFloat() / most).coerceIn(0f, 1f)
        addView(LinearLayout(context).apply { addView(View(context).apply { background = round(Look.ACCENT, dp(2f)) }, LinearLayout.LayoutParams(0, -1, share)); addView(View(context), LinearLayout.LayoutParams(0, -1, 1 - share)) }) }, LinearLayout.LayoutParams(-1, dp(3)).apply { setMargins(dp(18), dp(2), dp(18), dp(10)) })
    for (p in t.words.filter { it.role == "user" }.flatMap { it.pieces }) { val s = Cards.Switch(this, p.seen); col.addView(cards.item(Icon(this, sign(p), 20, Look.SOFT), p.name, "${short(p.tokens)} tokens", s) { s.on = !s.on; p.seen = s.on; t.keep(this); gauge?.invoke() }) }
    Mcp.all().filter { it.on }.let { l -> if (l.isNotEmpty() && Prefs.aiTools && Prefs.aiProvider != "odysseus") words("It can also use the tools of ${l.joinToString(", ") { it.name }}. You are asked first.", 13f, Look.MUTED) }
    cards.open(col)
}

private fun MainActivity.askMore() {
    val t = talk
    val col = cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
    fun item(icon: String, name: String, note: String = "", act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name, note) { cards.close(true); act() })
    if (t.words.isNotEmpty()) item(Look.PLUS, "New conversation") { t.clear(); sheets.refresh() }
    if (!t.private) item(Look.CLOCK, "Conversations") { chatsPage { c -> t.take(c); sheets.back() } }
    if (t.make.isEmpty()) {
        if (t.pieces.none { it.kind == "page" } && tabs.active.let { !it.isHome && it.session != null }) item(Look.GLOBE, "The page you were on") { pageText { t.pieces += page(it); if (sheets.top == "Ask") sheets.refresh() } }
        if (Prefs.aiProvider != "odysseus" || t.pieces.isEmpty()) item(Look.PICTURE, if (Ai.can.takes("image")) "Pictures or files" else "Files") { pickFiles(arrayOf("*/*"), true) { l -> attach(t, l) } }
    }
    if (t.words.isNotEmpty()) item(Look.SAVE, "Save as a file", "Markdown") { export(t.title.ifEmpty { Chats.title(t.words[0].text) }, t.words.toList()) }
    if (Prefs.aiProvider != "odysseus") { val s = Cards.Switch(this, Prefs.aiTools); col.addView(cards.item(Icon(this, Look.GLOBE, 20, Look.SOFT), "May look things up", "", s) { s.on = !s.on; Prefs.aiTools = s.on }) }
    item(Look.TUNE, "AI settings", Ai.name) { aiSettings() }
    cards.open(col)
}

private const val MOST_FILES = 4
/** Reads chosen files for the next question: pictures made smaller, words as words, sound and film where the model takes them. */
private fun MainActivity.attach(t: Talk, from: List<android.net.Uri>) {
    val can = Ai.can
    for (u in from.take(MOST_FILES)) Net.aside({
        val name = contentResolver.query(u, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null }?.let { Mcp.plain(it, 80) } ?: "File"
        val end = name.substringAfterLast('.', "").lowercase(); val type = contentResolver.getType(u) ?: ""
        val kind = when { type.startsWith("image/") -> "image"; end == "mp3" || end == "wav" -> "audio"; end == "mp4" -> "video"; else -> "file" }
        if (kind != "file" && !can.takes(kind)) throw Ai.Trouble(when (kind) { "image" -> "This model can’t look at pictures"; "audio" -> "This model can’t listen to recordings"; else -> "This model can’t watch films" })
        val most = when (kind) { "image" -> 40; "file" -> 8; else -> 20 } * 1024 * 1024
        val b = contentResolver.openInputStream(u)!!.use { it.readNBytesUpTo(most + 1) }
        if (b.size > most) throw Ai.Trouble("$name is too big (${most / 1024 / 1024} MB at most)")
        when (kind) {
            "image" -> Piece(kind, name, file = "${Notes.newId()}.jpg", bytes = java.io.ByteArrayOutputStream().also { smallPicture(b).compress(android.graphics.Bitmap.CompressFormat.JPEG, 86, it) }.toByteArray())
            "file" -> Piece(kind, name, wordsOf(end, b).trim().ifEmpty { throw Ai.Trouble("$name has no text to read") }.take(60_000))
            else -> Piece(kind, name, file = "${Notes.newId()}.$end", bytes = b)
        }
    }) { r ->
        val p = r.getOrNull()
        if (p == null) say((r.exceptionOrNull() as? Ai.Trouble)?.message ?: "That file can’t be read")
        else if (t.pieces.size >= MOST_FILES) say("At most $MOST_FILES at once")
        else { t.pieces += p; gauge?.invoke() }
    }
}
/** The words in a file: plain text, a Word document, and a PDF where Android can read them (15 and newer). */
fun wordsOf(end: String, b: ByteArray): String = when (end) {
    "docx" -> java.util.zip.ZipInputStream(b.inputStream()).use { z -> generateSequence { z.nextEntry }.find { it.name == "word/document.xml" } ?: throw Ai.Trouble("This is not a Word document"); Ai.plain(String(z.readNBytesUpTo(20_000_000)).replace("</w:p>", " \u0001 ")).replace(Regex(" ?\u0001 ?"), "\n") }
    "pdf" -> {
        if (android.os.Build.VERSION.SDK_INT < 35) throw Ai.Trouble("PDF files can only be read on Android 15 and newer")
        val f = java.io.File.createTempFile("ask", ".pdf")
        try { f.writeBytes(b); android.graphics.pdf.PdfRenderer(android.os.ParcelFileDescriptor.open(f, android.os.ParcelFileDescriptor.MODE_READ_ONLY)).use { d -> (0 until minOf(d.pageCount, 200)).joinToString("\n") { i -> d.openPage(i).use { p -> p.textContents.joinToString("\n") { it.text } } } } } finally { f.delete() }
    }
    else -> if (b.take(4000).any { it == 0.toByte() }) throw Ai.Trouble("Only text, Word, PDF, pictures and what the model takes can go along") else String(b)
}

fun MainActivity.aiSettings(): Unit = sheets.open("AI and Odysseus") {
    words("Optional. Nothing is sent anywhere until you ask something.")
    choice("Who answers", "", listOf("none" to "Nobody", "local" to "Your own model", "cloud" to "A service with a key", "odysseus" to "Odysseus"), Prefs.aiProvider) { if (it != Prefs.aiProvider) { Prefs.aiUrl = ""; Prefs.aiModel = "" }; Prefs.aiProvider = it }
    val kind = Prefs.aiProvider
    if (kind == "none") return@open
    field(when (kind) { "local" -> "Address of Ollama, LM Studio or the like"; "odysseus" -> "Address of your server"; else -> "Address of the service" }, when (kind) { "local" -> "http://192.168.1.20:11434"; "odysseus" -> "http://100.64.0.1:8000"; else -> "https://api.openai.com/v1" }, Prefs.aiUrl) { Prefs.aiUrl = it.trim() }
    if (kind == "local") words("The model runs on a computer in your network, which has to accept others: Ollama does with OLLAMA_HOST=0.0.0.0.", 13f)
    if (kind != "local") {
        val have = Vault.kept(kind).isNotEmpty() && Ai.mine()
        field(if (kind == "odysseus") "Token" else "Key", if (have) "Saved. Type to replace it" else "", "", secret = true) { if (it.isNotEmpty()) Ai.key(it.trim()) }
        words("Kept locked by Android’s Keystore. It is not in backups and never shown again.", 13f)
        if (have) button("Forget it") { Ai.key(""); sheets.refresh() }
    }
    if (kind != "odysseus") field("Model", if (kind == "local") "llama3.2" else "The name the service gives it", Prefs.aiModel) { Prefs.aiModel = it.trim() }
    button("Test the connection", true) {
        hideKeyboard(); say("Asking")
        Net.aside({ Ai.models() }) { r ->
            val e = r.exceptionOrNull()
            if (e != null && sheets.top == "AI and Odysseus") sheets.refresh()
            if (e != null) return@aside cards.question("No connection", e.message ?: "", buttons = listOf("OK" to {}))
            val all = r.getOrThrow()
            if (kind == "odysseus" || all.isEmpty()) say("Connected") else choose("Connected. Which model?", all.take(200).map { it to it }, Prefs.aiModel) { Prefs.aiModel = it; if (sheets.top == "AI and Odysseus") sheets.refresh() }
        }
    }
    if (kind != "odysseus") switch("May search and read the web", "For questions about something current. Its searches go to DuckDuckGo. It can open tabs, but not click or type in them.", Prefs.aiTools) { Prefs.aiTools = it }
    if (kind != "odysseus") {
        group("Tools of other programs")
        words("Servers that speak the Model Context Protocol (MCP). You are asked before each use." + if (Prefs.aiTools) "" else " They rest while “May search and read the web” is off.", 13f)
        for (s in Mcp.all()) link(s.name, listOf(if (s.on) "On" else "Off", Address.host(s.url), "${s.tools.size} ${if (s.tools.size == 1) "tool" else "tools"}").joinToString(", "), Look.PUZZLE) { serverPage(s.id) }
        link("Add a server", "", Look.PLUS) { serverPage() }
    }
    if (Talk.plain.words.isEmpty()) link("Ask something", "", Look.STAR) { askPage() }
}
