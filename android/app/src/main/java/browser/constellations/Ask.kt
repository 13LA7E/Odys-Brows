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
object Talk { val words = ArrayList<Ai.Words>(); val sources = ArrayList<Ai.Source>(); var page: Pair<String, String>? = null; var run: Ai.Run? = null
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
fun MainActivity.askAboutPage() {
    val t = tabs.active
    val s = t.session ?: return
    Talk.clear()
    s.sessionPageExtractor.pageContent.accept({ words ->
        if (t !== tabs.active) return@accept
        if (words.isNullOrBlank()) say("This page has no text to read") else { Talk.page = "${t.name} (${t.url})" to words; askPage() }
    }, { say("This page can’t be read") })
}

fun MainActivity.askPage(): Unit = sheets.open("Ask", { Talk.run?.stop() }) {
    if (!Ai.on) { words("Set up your own model, a key or your Odysseus server first. The browser works fully without."); link("AI settings", "", Look.TUNE) { aiSettings() }; return@open }
    Talk.page?.let { p -> row("About this page", p.first, Icon(context, Look.PAGE, 20, Look.SOFT), button("Leave the page out", Icon(context, Look.CLOSE, 16, Look.SOFT)) { Talk.page = null; sheets.refresh() }.apply { layoutParams = LinearLayout.LayoutParams(dp(48), dp(48)) }) }
    for (w in Talk.words) if (w.role == "user") group(w.text) else words(rich(w.text), 15.5f, Look.TEXT).apply { setTextIsSelectable(true) }
    val row = LinearLayout(context).apply { setPadding(dp(24), 0, dp(24), 0) }
    addView(HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false; addView(row) })
    sources(row)
    val coming = part()
    var typed = ""
    lateinit var f: android.widget.EditText
    f = field("", if (Talk.words.isEmpty()) "Your question" else "Ask on", "", lines = 2) { typed = it }
    lateinit var b: TextView
    b = button("Ask", true) {
        if (Talk.run != null) { Talk.run?.stop(); return@button }
        if (typed.isBlank()) return@button
        hideKeyboard()
        Talk.words += Ai.Words("user", typed.trim())
        coming.group(typed.trim())
        val a = coming.words("One moment…", 15.5f)
        f.setText("")
        b.text = "Stop"
        run({ a.setTextColor(Look.TEXT); a.text = it }, { a.text = it }, { sources(row) }) { bad -> if (bad != null) { a.text = bad; Talk.words.removeLastOrNull() }; b.text = "Ask" }
    }
    if (Talk.words.isNotEmpty()) button("Start anew") { Talk.clear(); sheets.refresh() }
    words("Answers come from ${Ai.name} and can be wrong." + (if (Talk.page != null) " The page’s text is sent along." else "") + " This conversation is gone when the app closes.", 13f)
    if (Talk.words.isEmpty()) f.requestFocus()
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
