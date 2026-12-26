package browser.constellations

import android.content.Context
import android.util.AtomicFile
import android.view.Gravity
import android.widget.LinearLayout
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/**
 * Open tabs, shared with your computers (M-03b, `docs/SYNC.md`; its other half is `app/sync/src/tabs.rs`). While the app is
 * in front it asks each computer every few seconds; both say what is new. A sent tab stays here until the computer has
 * said that it arrived, and one that came stays until it was looked at.
 */
object Shared {
    class Page(val title: String, val url: String) { fun json(): JSONObject = JSONObject().put("title", title).put("url", url) }
    class Sent(val id: String, val at: Long, val page: Page, val from: String = "") { fun json(): JSONObject = page.json().put("id", id).put("at", at).put("from", from) }
    /** What is known of one computer. `v` names the list it sent last. */
    class Held { var tabs = emptyList<Page>(); var v = ""; var at = 0L; val out = ArrayList<Sent>() }

    private const val MOST_TABS = 500
    private const val MOST_SENT = 100
    private const val REMEMBERED = 300
    private const val OFTEN = 5L

    private lateinit var file: AtomicFile
    private val held = HashMap<String, Held>()
    private val inbox = ArrayList<Sent>()
    private val arrived = ArrayList<String>()
    /** Switched off here: these computers still have to hear that they should forget what is open. */
    private val owed = HashSet<String>()
    private var own = emptyList<Page>()

    // Only on the thread that talks:
    private val thread = Executors.newSingleThreadScheduledExecutor { r -> Thread(r, "sync").apply { isDaemon = true } }
    private val lines = HashMap<String, Link.Line>()
    private val told = HashMap<String, String>()
    private val acks = HashMap<String, List<String>>()
    private val next = HashMap<String, Long>()
    /** How far each computer has read this phone's bookmarks and history. */
    private val read = HashMap<String, Merge.At>()
    private lateinit var book: Book
    private var counted = 0
    @Volatile private var front = false
    /** The clocks were too far apart: "the later change wins" would mean nothing. */
    @Volatile var clocks = false; private set
    /** A computer wants to delete many bookmarks here: which one, and how many. */
    @Volatile var asked: Pair<Link.Computer, Int>? = null; private set
    /** Called on the main thread after each round. */
    var watcher: () -> Unit = {}

    fun begin(c: Context, b: Book) {
        if (::file.isInitialized) return
        book = b
        file = AtomicFile(File(c.filesDir, "shared.json"))
        runCatching { JSONObject(String(file.readFully())) }.getOrNull()?.let { o ->
            o.optJSONObject("held")?.let { all -> for (id in all.keys()) all.optJSONObject(id)?.let { h -> held[id] = Held().apply { tabs = pages(h.optJSONArray("tabs")); v = h.optString("v"); at = h.optLong("at"); out += sent(h.optJSONArray("out")) } } }
            inbox += sent(o.optJSONArray("inbox"))
            o.optJSONArray("arrived")?.let { l -> for (i in 0 until l.length()) arrived += l.optString(i) }
            o.optJSONArray("owed")?.let { l -> for (i in 0 until l.length()) owed += l.optString(i) }
        }
        thread.scheduleWithFixedDelay({ if (front) runCatching { round() } }, 1, OFTEN, TimeUnit.SECONDS)
    }

    // --- What arrives is data from elsewhere ---

    /** None for anything but an address on the web. One with a name and password in it is not passed on. */
    fun page(title: String, url: String): Page? {
        if (!url.startsWith("https://") && !url.startsWith("http://") || url.length > 8192 || url.any { it.isISOControl() || it.isWhitespace() }) return null
        val host = url.substringAfter("://").split('/', '?', '#')[0]
        return if (host.isEmpty() || '@' in host || '\\' in host) null else Page(line(title, 200), url)
    }
    private fun line(s: String, most: Int) = s.map { if (it.isISOControl()) ' ' else it }.filter { it !in '\u200b'..'\u200f' && it !in '\u202a'..'\u202e' && it !in '\u2066'..'\u2069' }.joinToString("").trim().take(most)
    private fun pages(l: JSONArray?) = (0 until minOf(l?.length() ?: 0, MOST_TABS)).mapNotNull { l!!.optJSONObject(it) }.mapNotNull { page(it.optString("title"), it.optString("url")) }
    private fun sent(l: JSONArray?) = (0 until minOf(l?.length() ?: 0, MOST_SENT)).mapNotNull { l!!.optJSONObject(it) }.mapNotNull { o -> page(o.optString("title"), o.optString("url"))?.let { Sent(o.optString("id"), o.optLong("at"), it, line(o.optString("from"), 40)) } }
    private val ID = Regex("[\\w-]{1,40}")

    // --- For the pages of the app ---

    @Synchronized fun of(computer: String): Held? = held[computer]
    @Synchronized fun arrivals(): List<Sent> = inbox.toList()
    @Synchronized fun looked(s: Sent) { inbox.removeAll { it.id == s.id }; save() }
    @Synchronized fun waits(id: String) = held.values.any { h -> h.out.any { it.id == id } }

    /** What is open here. The caller leaves out what is private. */
    @Synchronized fun own(open: List<Page>) { own = open.take(MOST_TABS) }

    /** Puts a tab on its way and says a little later whether it has arrived. */
    fun send(c: Link.Computer, p: Page, said: (Boolean) -> Unit) {
        val s = Sent(Base64.getUrlEncoder().withoutPadding().encodeToString(ByteArray(12).also { SecureRandom().nextBytes(it) }), System.currentTimeMillis() / 1000, p)
        val room = synchronized(this) { val h = held.getOrPut(c.id) { Held() }; (h.out.size < MOST_SENT).also { if (it) { h.out += s; save() } } }
        var answered = false
        fun answer(there: Boolean) { if (!answered) { answered = true; said(there) } }
        if (!room) { answer(false); return }
        // Looking for a computer that is off can take long. Nobody is kept waiting for that.
        Net.main(6000) { answer(!waits(s.id)) }
        thread.execute { next.remove(c.id); runCatching { round() }; val there = !waits(s.id); Net.main { answer(there) } }
    }

    /** The app came to the front, or left it: then the computers hear the latest once more. */
    fun front(on: Boolean) {
        front = on
        thread.execute {
            if (on) next.clear() else {
                runCatching { round(known = true) }
                if (!front) { lines.values.forEach { it.close() }; lines.clear() }
            }
        }
    }

    /** Whether the history is shared. `clearHistory` would clear it everywhere. */
    val visits get() = Prefs.syncVisits && !Prefs.clearHistory

    fun decide(delete: Boolean) { asked = null; thread.execute { runCatching { book.withMarks { it.decide(delete, System.currentTimeMillis()) }; round() } } }
    /** The settings changed what is shared of the history. */
    fun again() = thread.execute { runCatching { ready() } }
    private fun ready(): List<Link.Computer> = Link.computers().also { all -> book.shareWith(all.map { it.id }.toSet(), !Prefs.clearHistory) }

    /** Switched off, or a computer was removed: nothing of theirs stays here. */
    fun tidy() {
        val on = Prefs.syncTabs
        thread.execute {
            val all = Link.computers().map { it.id }.toSet()
            val left = if (on) all else emptySet()
            synchronized(this) { held.keys.retainAll(left); owed.clear(); if (!on) { inbox.clear(); owed += all }; save() }
            next.clear()
            runCatching { ready() }
            if (asked?.let { it.first.id !in all } == true) asked = null
            // The computers forget what is open here, too; one out of reach hears it when it is back.
            if (!on) runCatching { round() }
            for (id in lines.keys - left) lines.remove(id)?.close()
            Net.main { watcher() }
        }
    }

    // --- Talking ---

    /** `known`: only over connections that are there already. */
    private fun round(known: Boolean = false) {
        val on = Prefs.syncTabs
        for (c in ready()) {
            if (!on && !Prefs.syncMarks && !visits && synchronized(this) { c.id !in owed }) continue
            val there = lines[c.id]
            if (there == null && (known || System.currentTimeMillis() < (next[c.id] ?: 0))) continue
            // A connection from before may have broken unnoticed: then once more over a new one.
            if (there != null && runCatching { talk(c, there, on) }.isSuccess) continue
            lines.remove(c.id)?.close()
            if (known) continue
            try {
                val l = Link.call(c); lines[c.id] = l
                told.keys.removeAll { k -> k.startsWith(c.id) }; read.keys.removeAll { k -> k.startsWith(c.id) }
                talk(c, l, on)
            } catch (e: Throwable) { // also what is no Exception: an answer that is nested without end
                lines.remove(c.id)?.close()
                if (!on && e is Link.Refused) settled(c.id) // it no longer knows this phone
                next[c.id] = System.currentTimeMillis() + if (e is Link.Refused) 600_000 else 60_000
            }
        }
        Net.main { watcher() }
    }
    private fun talk(c: Link.Computer, l: Link.Line, on: Boolean) {
        // Once more when something came, so that the computer soon hears that it arrived.
        if (on) { if (exchange(c, l)) exchange(c, l) } else if (synchronized(this) { c.id in owed }) {
            l.ask(JSONObject().put("do", "tabs").put("tabs", JSONArray()).put("others", JSONArray()))
            settled(c.id)
        }
        lists(c, l)
    }

    /** Bookmarks and history (M-03c), a part at a time, until neither side has anything new. */
    private fun lists(c: Link.Computer, l: Link.Line) {
        var marks = Prefs.syncMarks; var visits = visits
        val m = "${c.id} marks"; val v = "${c.id} visits"
        for (i in 1..200) {
            if (!marks && !visits) return
            val ask = JSONObject().put("do", "sync").put("now", System.currentTimeMillis())
            if (marks) ask.put("marks", book.withMarks { write(Merge.ask(it, c.id, read[m])) { i -> i.mark?.let { e -> JSONObject().put("url", e.url).put("title", e.title).put("folder", e.folder).put("added", e.added) } ?: gone(i.id) } })
            if (visits) ask.put("visits", book.withVisits { write(Merge.ask(it, c.id, read[v])) { i -> if (i.url == null) gone(i.id) else JSONObject().put("id", i.id).put("time", i.time).put("url", i.url).put("title", i.title) } })
            val a = l.ask(ask)
            clocks = a.optString("no") == "clock"
            if (!a.optBoolean("ok")) return
            // What is switched off over there, or silent, has its next turn in the next round.
            marks = marks && a.optJSONObject("marks")?.let { part -> parse(part) { o -> o.long("changed")?.let { t -> if (o.optBoolean("gone")) o.optString("id").takeIf(Merge::plain)?.let { id -> Marks.Change(id, t, null) } else o.long("added")?.let { Marks.entry(o.optString("url"), o.optString("title"), o.optString("folder"), it) }?.let { e -> Marks.Change(e.id(), t, e) } } } }?.let { p ->
                val before = book.withMarks { it.have(c.id) } to read[m]
                val many = book.withMarks { Merge.hear(it, c.id, p); it.asked }
                // Asked once the number stands still: they may be deleting over there right now.
                val n = many?.ids?.size ?: 0
                asked = if (many == null || n != counted) null else Link.computers().find { it.id == many.device }?.let { it to n }
                counted = n
                read[m] = p.have
                before != book.withMarks { it.have(c.id) } to p.have
            } ?: false
            visits = visits && a.optJSONObject("visits")?.let { part -> parse(part) { o -> val id = o.optString("id").takeIf(Merge::plain); val t = o.long("changed"); if (id == null || t == null) null else if (o.optBoolean("gone")) Visits.Change(id, t, 0, null, "") else o.long("time")?.let { at -> o.optString("url").takeIf(Merge::shared)?.let { Visits.Change(id, t, at, it, Merge.clean(o.optString("title"), 200)) } } } }?.let { p ->
                val before = book.withVisits { it.have(c.id) } to read[v]
                book.withVisits { Merge.hear(it, c.id, p) }
                read[v] = p.have
                before != book.withVisits { it.have(c.id) } to p.have
            } ?: false
        }
    }
    private fun gone(id: String) = JSONObject().put("id", id).put("gone", true)
    private fun JSONObject.long(k: String) = (opt(k) as? Number)?.toLong()?.takeIf { it in 0..Merge.LATEST }
    private fun <T> write(p: Merge.Part<T>, item: (T) -> JSONObject) = JSONObject().put("epoch", p.epoch).put("have", JSONArray().put(p.have.epoch).put(p.have.n)).apply {
        if (p.items != null) put("from", p.from).put("upto", p.upto).put("items", JSONArray(p.items.map { i -> item(i).put("changed", when (i) { is Marks.Change -> i.changed; is Visits.Change -> i.changed; else -> 0 }) }))
    }
    private fun <T : Any> parse(o: JSONObject, item: (JSONObject) -> T?): Merge.Part<T>? {
        val epoch = o.optString("epoch").takeIf(Merge::plain) ?: return null
        val have = o.optJSONArray("have") ?: return null
        val items = o.optJSONArray("items") ?: return null
        if (items.length() > Merge.MOST) return null
        return Merge.Part(epoch, Merge.At(have.optString(0), have.optLong(1)), o.optLong("from"), o.optLong("upto"), (0 until items.length()).mapNotNull { items.optJSONObject(it) }.mapNotNull(item))
    }

    @Synchronized private fun settled(id: String) { owed.remove(id); save() }

    private fun exchange(c: Link.Computer, l: Link.Line): Boolean {
        val m = JSONObject().put("do", "tabs")
        val mine: String; val theirs: String; val got = acks[c.id] ?: emptyList()
        synchronized(this) {
            val h = held.getOrPut(c.id) { Held() }
            mine = JSONArray(own.map { it.json() }).toString()
            // The phone meets all computers; one hears from it what is open on the others.
            theirs = JSONArray(Link.computers().filter { it.id != c.id }.mapNotNull { o -> held[o.id]?.takeIf { it.at > 0 }?.let { JSONObject().put("name", o.name).put("at", it.at).put("tabs", JSONArray(it.tabs.map { t -> t.json() })) } }).toString()
            m.put("have", h.v).put("send", JSONArray(h.out.map { it.json() })).put("got", JSONArray(got))
        }
        if (told[c.id] != stamp(mine)) m.put("tabs", JSONArray(mine))
        if (told[c.id + " others"] != stamp(theirs)) m.put("others", JSONArray(theirs))
        val a = l.ask(m)
        if (a.optString("no") == "off") { synchronized(this) { held[c.id]?.apply { tabs = emptyList(); v = "" }; save() }; return false }
        if (!a.optBoolean("ok")) throw Link.Refused(a.optString("no"))
        told[c.id] = stamp(mine); told[c.id + " others"] = stamp(theirs)
        val new = ArrayList<String>()
        synchronized(this) {
            val h = held.getOrPut(c.id) { Held() }
            var changed = false
            a.optJSONArray("got")?.let { g -> val ids = (0 until g.length()).map { g.optString(it) }.toSet(); if (h.out.removeAll { it.id in ids }) changed = true }
            a.optJSONArray("tabs")?.let { h.tabs = pages(it); h.v = a.optString("v").take(64); changed = true }
            val send = a.optJSONArray("send") ?: JSONArray()
            for (i in 0 until minOf(send.length(), MOST_SENT)) {
                val o = send.optJSONObject(i) ?: continue
                val id = o.optString("id"); if (!ID.matches(id)) continue
                if (id !in arrived) {
                    if (inbox.size >= MOST_SENT) break // it stays there until there is room
                    page(o.optString("title"), o.optString("url"))?.let { inbox += Sent(id, o.optLong("at").coerceIn(0, System.currentTimeMillis() / 1000), it, c.name) }
                    arrived += id; changed = true
                }
                new += id
            }
            while (arrived.size > REMEMBERED) arrived.removeAt(0)
            h.at = System.currentTimeMillis() / 1000
            // Only what is safely written down is said to have arrived.
            if (changed && !save()) new.clear()
        }
        acks[c.id] = new
        return new.isNotEmpty()
    }
    private fun stamp(s: String) = Base64.getEncoder().encodeToString(MessageDigest.getInstance("SHA-256").digest(s.toByteArray()))

    private fun save(): Boolean {
        val o = JSONObject().put("inbox", JSONArray(inbox.map { it.json() })).put("arrived", JSONArray(arrived)).put("owed", JSONArray(owed))
        o.put("held", JSONObject().apply { for ((id, h) in held) put(id, JSONObject().put("tabs", JSONArray(h.tabs.map { it.json() })).put("v", h.v).put("at", h.at).put("out", JSONArray(h.out.map { it.json() }))) })
        val s = runCatching { file.startWrite() }.getOrNull() ?: return false
        return try { s.write(o.toString().toByteArray()); file.finishWrite(s); true } catch (_: java.io.IOException) { file.failWrite(s); false }
    }
}

// --- What of it is seen ---

fun ago(seconds: Long): String {
    val now = System.currentTimeMillis(); val minute = android.text.format.DateUtils.MINUTE_IN_MILLIS
    return if (now - seconds * 1000 < minute) "just now" else android.text.format.DateUtils.getRelativeTimeSpanString(seconds * 1000, now, minute).toString().replaceFirstChar { it.lowercase() }
}

/** For the page menu: a line for each computer the open page can be sent to. */
fun MainActivity.sendTo(t: Tab): List<Pair<String, () -> Unit>> {
    if (t.private || !Prefs.syncTabs) return emptyList()
    val p = Shared.page(t.title, t.url) ?: return emptyList()
    val all = Link.computers()
    return all.take(4).map { c ->
        (if (all.size == 1) "Send to your computer" else "Send to ${c.name}") to {
            say("Sending")
            Shared.send(c, p) { there -> say(if (there) "Sent to “${c.name}”" else "“${c.name}” gets it when both are on and in reach") }
        }
    }
}

/** What is open on a computer; a tap opens one here. */
fun MainActivity.tabsOn(id: String) {
    val c = Link.computers().find { it.id == id } ?: return
    sheets.open("On ${c.name}") {
        val h = Shared.of(id)
        if (h == null || h.tabs.isEmpty()) words("Nothing is open there, as far as this phone knows.") else words("As of ${ago(h.at)}. A tap opens a page here.")
        for (t in h?.tabs ?: emptyList()) row(t.title.ifBlank { Address.site(t.url) }, Address.site(t.url), star(9, Look.NODE), act = { visit(t.url) })
    }
}

/** A tab that a computer sent. `later`: closed without an answer; it is asked again when the app comes back. */
fun MainActivity.arrival(s: Shared.Sent, keep: () -> Unit, open: () -> Unit, later: () -> Unit) {
    val col = cards.column()
    col.setPadding(dp(18), dp(18), dp(18), dp(6))
    col.addView(text("From ${if (Link.computers().size > 1) "“${s.from}”" else "your computer"}, ${ago(s.at)}", 13.5f, Look.MUTED))
    col.addView(text(s.page.title.ifBlank { s.page.url }, 16f, Look.TEXT, 500, oneLine = false).apply { maxLines = 3; ellipsize = android.text.TextUtils.TruncateAt.END }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })
    col.addView(text(Address.site(s.page.url), 13.5f, Look.MUTED), LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(4) })
    val row = LinearLayout(this)
    fun button(name: String, main: Boolean, act: () -> Unit) = row.addView(text(name, 15f, if (main) Look.ACCENT else Look.SOFT, if (main) 500 else 400).apply {
        gravity = Gravity.CENTER; setPadding(dp(14), 0, dp(14), 0); background = press(null, dp(24f)); setOnClickListener { cards.close(true); Shared.looked(s); act() }
    }, -2, dp(48))
    button("Open now", true, open)
    button("Keep in the trail", false, keep)
    col.addView(row, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8); marginStart = -dp(14) })
    cards.open(col, dim = false, closed = later)
}
