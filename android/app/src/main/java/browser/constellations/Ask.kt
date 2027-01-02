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

/** The conversation, in memory until the app is closed. */
object Talk { val words = ArrayList<Ai.Words>(); val sources = ArrayList<Ai.Source>(); var page: Pair<String, String>? = null; var run: Ai.Run? = null; var waiting = false
    fun clear() { run?.stop(); run = null; words.clear(); sources.clear(); page = null } }

/** **Bold**, `code`, lists and headings; everything else as it is. */
fun rich(text: String): CharSequence {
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
    return out
}

private fun MainActivity.sources(row: LinearLayout) {
    row.removeAllViews()
    for (s in Talk.sources.distinctBy { it.url }.take(8)) row.addView(text(s.title.ifBlank { Address.site(s.url) }.take(28), 13f, Look.SOFT).apply {
        gravity = Gravity.CENTER; setPadding(dp(12), 0, dp(12), 0); background = press(round(0x12FFFFFF, dp(8f)), dp(8f)); contentDescription = "Source: ${s.title}"
        setOnClickListener { cards.close(true); visit(s.url) }
    }, LinearLayout.LayoutParams(-2, dp(48)).apply { marginEnd = dp(8) })
}

/** Runs the last question of the conversation. */
private fun MainActivity.run(say: (CharSequence) -> Unit, step: (String) -> Unit, more: () -> Unit, end: (String?) -> Unit) {
    val run = Ai.Run().also { Talk.run?.stop(); Talk.run = it }
    val words = Talk.words.toList(); val page = Talk.page
    fun mine(f: () -> Unit) = Net.main { if (Talk.run === run && !isDestroyed) f() }
    Net.aside({ Ai.answer(words, page?.let { "${it.first}\n${it.second}" }, run, { t -> mine { say(rich(t)) } }, { s -> mine { step(s) } }, { s -> mine { Talk.sources += s; more() } }, { u -> mine { val t = tabs.add(u, tabs.active.takeIf { !it.isHome }); changed(t); say("A new tab: ${Address.site(u)}", "Go there") { pick(t) } } }) }) { r ->
        if (Talk.run !== run) return@aside
        Talk.run = null
        r.getOrNull()?.takeIf { it.isNotBlank() }?.let { Talk.words += Ai.Words("assistant", it); say(rich(it)); end(null) } ?: end(if (run.stopped) "Stopped" else (r.exceptionOrNull() as? Ai.Trouble)?.message ?: if (r.isSuccess) "There was no answer." else "Something went wrong.")
    }
}

/** An answer in a card above the bar. */
fun MainActivity.ask(question: String) {
    Talk.clear()
    Talk.words += Ai.Words("user", question)
    val col = cards.column().apply { setPadding(dp(20), dp(10), dp(8), dp(10)) }
    val head = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
    head.addView(text(question, 13.5f, Look.MUTED, oneLine = false).apply { maxLines = 2 }, LinearLayout.LayoutParams(0, -2, 1f))
    head.addView(button("Close", Icon(this, Look.CLOSE, 18, Look.SOFT)) { cards.close() }, LinearLayout.LayoutParams(dp(48), dp(48)))
    col.addView(head)
    val answer = text("One moment…", 15.5f, Look.MUTED, oneLine = false).apply { setPadding(0, dp(2), dp(12), dp(10)); setTextIsSelectable(true); accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE }
    col.addView(answer)
    val row = LinearLayout(this)
    col.addView(HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false; addView(row) })
    val foot = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL }
    foot.addView(text("Answered by ${Ai.name}", 12.5f, Look.MUTED), LinearLayout.LayoutParams(0, -2, 1f))
    val go = text("Stop", 14f, Look.ACCENT, 500).apply { gravity = Gravity.CENTER; setPadding(dp(14), 0, dp(14), 0); background = press(null, dp(24f)); setOnClickListener { Talk.run?.stop() } }
    foot.addView(go, LinearLayout.LayoutParams(-2, dp(48)))
    col.addView(foot)
    cards.open(col) { Talk.run?.stop() }
    run({ answer.setTextColor(Look.TEXT); answer.text = it }, { answer.text = it }, { sources(row) }) { bad ->
        if (bad != null) { answer.setTextColor(Look.SOFT); answer.text = bad }
        go.text = "Continue"
        go.setOnClickListener { cards.close(true); askPage() }
    }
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
fun MainActivity.askAboutPage() = pageText { Talk.clear(); Talk.page = it; askPage() }

/** What to begin with. The second: whether the page in front goes along. */
private val BEGIN = listOf("Summarise the page I have open" to true, "Look up today’s top tech news" to false, "Explain how a browser shows a page, in simple steps" to false, "Suggest a good pasta recipe" to false)

/** The conversation. It begins with one thing to look at, the field in the middle; later the field stands at the lower edge. */
fun MainActivity.askPage(): Unit = sheets.open("Ask", { Talk.run?.stop() }) {
    if (!Ai.on) { words("Set up your own model, a key or your Odysseus server first. The browser works fully without."); link("AI settings", "", Look.TUNE) { aiSettings() }; return@open }
    val name = getChildAt(1); val back = getChildAt(0); removeAllViews()
    val top = LinearLayout(context).apply { gravity = Gravity.CENTER_VERTICAL }
    val waiting = if (Talk.waiting) Talk.words.removeAt(Talk.words.lastIndex).text else null; Talk.waiting = false
    val fresh = Talk.words.isEmpty() && waiting == null
    top.addView(back, dp(48), dp(48)); top.addView(View(context), LinearLayout.LayoutParams(0, 1, 1f))
    top.addView(button("More", Icon(context, Look.MORE, 20, Look.SOFT)) { askMore() }, dp(48), dp(48))
    addView(top, LinearLayout.LayoutParams(-1, dp(48)).apply { marginStart = dp(8); marginEnd = dp(8); topMargin = dp(8) })
    if (fresh) {
        addView(View(context), LinearLayout.LayoutParams(1, 0, 2f))
        addView(android.widget.ImageView(context).apply { setImageDrawable(star(34)) }, LinearLayout.LayoutParams(-1, dp(40)))
        (name as TextView).apply { text = greeting(); gravity = Gravity.CENTER; setPadding(dp(24), dp(14), dp(24), dp(22)) }
        addView(name)
    }
    val line = HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false }
    val row = LinearLayout(context).apply { setPadding(dp(24), 0, dp(24), 0) }; line.addView(row)
    for (w in Talk.words) if (w.role == "user") said(w.text) else words(rich(w.text), 15.5f, Look.TEXT).apply { setTextIsSelectable(true); setPadding(dp(24), dp(4), dp(24), dp(18)) }
    val coming = part()
    if (!fresh) { addView(line); sources(row); words("Answers come from ${Ai.name} and can be wrong. This conversation is gone when the app closes.", 12.5f) }

    // The field, with what goes along above it.
    val box = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL; background = round(Look.SURFACE, dp(20f)); setPadding(dp(6), dp(4), dp(6), dp(4)) }
    Talk.page?.let { p -> box.addView(text(p.first, 13f, Look.ACCENT).apply {
        gravity = Gravity.CENTER_VERTICAL; setPadding(dp(12), 0, dp(12), 0); background = press(round(0x12FFFFFF, dp(16f)), dp(16f)); compoundDrawablePadding = dp(8)
        setCompoundDrawablesWithIntrinsicBounds(Icon(context, Look.PAGE, 15, Look.ACCENT), null, Icon(context, Look.CLOSE, 13, Look.MUTED), null)
        contentDescription = "${p.first} goes along. Take it away"; setOnClickListener { Talk.page = null; sheets.refresh() }
    }, LinearLayout.LayoutParams(-2, dp(48)).apply { setMargins(dp(6), dp(6), dp(6), 0) }) }
    val f = cards.field(if (fresh) "Ask anything" else "Ask on").apply {
        contentDescription = hint; background = null; isSingleLine = false; maxLines = 6; gravity = Gravity.CENTER_VERTICAL; setPadding(dp(12), dp(12), dp(4), dp(12))
        inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_FLAG_MULTI_LINE or android.text.InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or android.text.InputType.TYPE_TEXT_FLAG_AUTO_CORRECT
        if (fresh) textSize = 16.5f
    }
    val b = button("Ask", Icon(context, Look.UP, 20, Look.ON_ACCENT)) { }
    b.background = press(round(Look.ACCENT, dp(24f)), dp(24f))
    fun ask(q: String) {
        if (q.isBlank() || Talk.run != null) return
        hideKeyboard()
        Talk.words += Ai.Words("user", q.trim())
        // From the start the field goes down to its place, and the conversation begins above it.
        if (fresh) { Talk.waiting = true; sheets.refresh(); return }
        coming.said(q.trim())
        val a = coming.words("One moment…", 15.5f).apply { accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE; setTextIsSelectable(true); setPadding(dp(24), dp(4), dp(24), dp(18)) }
        f.setText("")
        b.contentDescription = "Stop"; b.setImageDrawable(Icon(context, Look.HALT, 20, Look.ON_ACCENT))
        sheets.down()
        run({ a.setTextColor(Look.TEXT); a.text = it; sheets.down(true) }, { a.text = it }, { sources(row) }) { bad -> if (bad != null) { a.text = bad; Talk.words.removeLastOrNull() }; b.contentDescription = "Ask"; b.setImageDrawable(Icon(context, Look.UP, 20, Look.ON_ACCENT)) }
    }
    b.setOnClickListener { if (Talk.run != null) Talk.run?.stop() else ask(f.text.toString()) }
    box.addView(LinearLayout(context).apply { gravity = Gravity.BOTTOM; addView(f, LinearLayout.LayoutParams(0, -2, 1f)); addView(b, LinearLayout.LayoutParams(dp(48), dp(48))) })
    if (fresh) {
        addView(box, LinearLayout.LayoutParams(-1, -2).apply { marginStart = dp(20); marginEnd = dp(20) })
        val begin = part().apply { setPadding(0, dp(14), 0, 0) }
        BEGIN.forEachIndexed { i, (q, page) -> if (!page || Talk.page != null || tabs.active.let { !it.isHome && it.session != null }) begin.addView(text(q, 14.5f, Look.SOFT, oneLine = false).apply {
            gravity = Gravity.CENTER_VERTICAL; minHeight = dp(48); setPadding(dp(60), dp(8), dp(24), dp(8)); background = press(Bead(this, false, begin.childCount == 0, i == BEGIN.size - 1, 24f), 0f)
            setOnClickListener { if (page && Talk.page == null) pageText { Talk.page = it; ask(q) } else ask(q) }
        }) }
        addView(View(context), LinearLayout.LayoutParams(1, 0, 3f))
        f.requestFocus()
    } else {
        foot(LinearLayout(context).apply { addView(box, LinearLayout.LayoutParams(-1, -2).apply { setMargins(dp(12), dp(4), dp(12), dp(12)) }) })
        if (waiting != null) post { ask(waiting) } else sheets.down()
    }
}

/** What you have asked, at the right. */
private fun Sheet.said(words: String) = words(words, 15.5f, Look.TEXT).apply {
    background = round(0x14FFFFFF, dp(18f)); setPadding(dp(16), dp(10), dp(16), dp(10)); setTextIsSelectable(true)
    layoutParams = LinearLayout.LayoutParams(-2, -2).apply { gravity = Gravity.END; setMargins(dp(64), dp(14), dp(20), dp(12)) }
}

private fun MainActivity.askMore() {
    val col = cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
    fun item(icon: String, name: String, note: String = "", act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name, note) { cards.close(true); act() })
    if (Talk.words.isNotEmpty()) item(Look.PLUS, "New conversation") { Talk.clear(); sheets.refresh() }
    if (Talk.page == null && tabs.active.let { !it.isHome && it.session != null }) item(Look.PAGE, "The page you were on") { pageText { Talk.page = it; if (sheets.top == "Ask") sheets.refresh() } }
    if (Prefs.aiProvider != "odysseus") { val s = Cards.Switch(this, Prefs.aiTools); col.addView(cards.item(Icon(this, Look.GLOBE, 20, Look.SOFT), "May look things up", "", s) { s.on = !s.on; Prefs.aiTools = s.on }) }
    item(Look.TUNE, "AI settings", Ai.name) { aiSettings() }
    cards.open(col)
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
    if (Talk.words.isEmpty()) link("Ask something", "", Look.STAR) { askPage() }
}
