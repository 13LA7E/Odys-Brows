package browser.constellations

import android.content.Context
import android.util.AtomicFile
import org.json.JSONArray
import org.json.JSONObject
import org.mozilla.geckoview.GeckoSession
import java.io.File
import java.util.concurrent.Executors

/** One star. An empty address is the new tab page. `space`: 0 to 2, or PRIVATE. */
class Tab(val id: Int, var parent: Int = 0, var url: String = "", var title: String = "", var state: String? = null, var space: Int = 0) {
    /** The address it was pinned with; closing it only puts it to sleep there. */
    var pin: String? = null
    /** Where its star stands while it is pinned (`Places`), and whether its title spoke of something new since it was seen. */
    var place = -1
    var news = false
    val private get() = space == PRIVATE
    var session: GeckoSession? = null
    var used = System.currentTimeMillis()
    var progress = 100
    var secure = false
    var canBack = false
    var canForward = false
    var playing = false
    var muted = false
    var media: org.mozilla.geckoview.MediaSession? = null
    /** What the page says about what it plays: its name, its picture, and which buttons it has (`MediaSession.Feature`). */
    var track = ""
    var cover: android.graphics.Bitmap? = null
    var offers = 0L
    /** The film it is about, once that has played. */
    var film: Film? = null
    /** What of the phone it uses right now: 1 the camera, 2 the microphone, 3 both. */
    var uses = 0
    /** How much of its article is read, below 0 when it is none, and how many minutes are left. Never kept. */
    var read = -1f
    var left = 0
    /** The offer to translate it was seen and passed by. */
    var passed = false
    /** What the page has at its lower edge, as `foot.js` says it (0: nothing of note), and the colour there. */
    var foot = 0
    var ground = 0
    /** Of the video that fills the screen. */
    var shape: android.util.Rational? = null
    var desktop = false
    /** The page can be shown for reading. */
    var readable = false
    /** The language the page is in, when it is another one than the owner reads; and whether it is shown translated. */
    var foreign: String? = null
    var translated = false
    var fromOutside = false
    /** The search that was looked for anew (`Address.searchAgain`): once is enough. */
    var sought = ""
    /** Typed without "https://": the first load may offer the plain connection when it fails. */
    var guessed = false
    /** The page as it was last seen, for moving between tabs. Kept in memory only. */
    var picture: android.graphics.Bitmap? = null
    /** Where its site says its own icons are, the best first. */
    var signs = emptyList<String>()
    /** The page has drawn something. */
    var painted = false
    /** Until the engine has said how the connection is, the address says it. */
    val safe get() = if (session == null || progress < 100) url.startsWith("https:") else secure
    val isHome get() = url.isEmpty()
    val name get() = if (isHome) (if (private) "Private tab" else "New tab") else title.ifBlank { Address.site(url).ifEmpty { url } }
}

class Closed(val title: String, val url: String, val state: String?, val time: Long, val space: Int = 0)
const val PRIVATE = 3

/** The open tabs, the closed ones of the last day, and visited pages. Kept in the app's own folder only. */
class Tabs(c: Context) {
    /** Those of all spaces; `here` are the ones that are seen. */
    val open = ArrayList<Tab>()
    val closed = ArrayList<Closed>()
    val book = Book(c)
    private lateinit var now: Tab
    var active: Tab
        get() = now
        set(t) { now = t; space = t.space; last[t.space] = t.id; if (t.space != PRIVATE) shown = t.space }
    var space = 0
        private set
    /** The space to go back to from private tabs. */
    var shown = 0
        private set
    /** The id of the tab that was last looked at there. */
    fun lastIn(space: Int) = last[space]
    private val last = IntArray(4)
    val here get() = open.filter { it.space == space }
    private var next = 1
    private val file = AtomicFile(File(c.filesDir, "tabs.json"))
    private val disk = Executors.newSingleThreadExecutor()

    init {
        var chosen = 0
        read(file)?.let { o ->
            val list = o.optJSONArray("open") ?: JSONArray()
            for (i in 0 until list.length()) list.optJSONObject(i)?.let { t ->
                val tab = Tab(t.optInt("id"), t.optInt("parent"), t.optString("url"), t.optString("title"), t.optString("state").ifEmpty { null }, t.optInt("space").coerceIn(0, 2))
                tab.pin = t.optString("pin").ifEmpty { null }
                tab.place = t.optInt("place", -1)
                tab.used = t.optLong("used")
                if (tab.id > 0 && open.none { it.id == tab.id }) { open += tab; next = maxOf(next, tab.id + 1) }
            }
            chosen = o.optInt("active")
            o.optJSONArray("last")?.let { l -> for (i in 0..2) last[i] = l.optInt(i) }
            val gone = o.optJSONArray("closed") ?: JSONArray()
            for (i in 0 until gone.length()) gone.optJSONObject(i)?.let { closed += Closed(it.optString("title"), it.optString("url"), it.optString("state").ifEmpty { null }, it.optLong("time"), it.optInt("space").coerceIn(0, 2)) }
        }
        // Versions before 0.0.3 kept visited pages in a file.
        File(c.filesDir, "visits.json").takeIf { it.exists() }?.let { old ->
            read(AtomicFile(old))?.optJSONArray("visits")?.let { l -> for (i in 0 until l.length()) l.optJSONObject(i)?.let { v -> book.visited(v.optString("url"), v.optString("title"), v.optLong("time"), v.optInt("count", 1).coerceAtLeast(2)) } }
            old.delete()
        }
        forgetOld()
        for (s in 0..2) settle(s)
        val fresh = Prefs.startup == "New tab"
        active = open.find { it.id == chosen && !fresh } ?: open.takeIf { !fresh }?.lastOrNull() ?: open.find { it.isHome && it.space == 0 } ?: Tab(next++).also { open += it }
    }

    private fun read(f: AtomicFile) = runCatching { JSONObject(String(f.readFully())) }.getOrNull()

    /** A new tab: after its parent's last descendant, or at the end of the trail. */
    fun add(url: String = "", parent: Tab? = null, space: Int = parent?.space ?: this.space): Tab {
        val t = Tab(next++, parent?.id ?: 0, url, space = space)
        val at = parent?.takeIf { it in open && it.pin == null }?.let { p -> tree(p.space).let { l -> val i = l.indexOfFirst { it.first === p }; l.drop(i + 1).takeWhile { it.second > l[i].second }.lastOrNull()?.first ?: p } }
        if (at == null) open += t else open.add(open.indexOf(at) + 1, t)
        return t
    }

    /** Takes a tab out; its children move up to its parent. Gives the tab to show next. */
    fun remove(t: Tab): Tab {
        val all = here.let { h -> if (t in h) h else open.filter { it.space == t.space } }
        val i = all.indexOf(t)
        if (!t.isHome && !t.private) { closed.add(0, Closed(t.name, t.url, t.state, System.currentTimeMillis(), t.space)); forgetOld() }
        unlink(t)
        open.remove(t)
        val left = all - t
        if (left.isEmpty()) return if (t.private) seen(shown) else add(space = t.space)
        return left.find { it.id == t.parent } ?: left[i.coerceIn(0, left.size - 1)]
    }

    /** A branch goes on without the tab between. A free star is joined only to what was really opened from it, or what it was opened from (G5). */
    fun unlink(t: Tab) {
        val above = open.find { it.id == t.parent }
        val heir = if (t.pin != null || above?.pin != null) 0 else t.parent
        open.forEach { if (it.parent == t.id) it.parent = if (it.pin != null) 0 else heir }
    }

    fun pins(space: Int = this.space) = open.filter { it.space == space && it.pin != null }
    /** Every pinned tab of a space has a place of its own. */
    fun settle(space: Int) { val p = pins(space); Places.settle(p.map { it.place }).forEachIndexed { i, at -> p[i].place = at } }

    /** From private tabs to where the owner was before. */
    fun back() = seen(shown)

    /** The tab that was last looked at in a space, or a new one. */
    fun seen(space: Int) = open.find { it.id == last[space] && it.space == space } ?: open.filter { it.space == space }.maxByOrNull { it.used } ?: add(space = space)

    fun relight(c: Closed): Tab { closed.remove(c); return add(c.url, space = c.space).also { it.title = c.title; it.state = c.state } }

    /** In the order of the trail, with how deep each one hangs. The pinned ones come first and hang on nothing. */
    fun tree(space: Int = this.space): List<Pair<Tab, Int>> {
        val out = ArrayList<Pair<Tab, Int>>()
        val free = pins(space).map { it.id }
        fun above(t: Tab) = if (t.pin != null || t.parent in free) 0 else t.parent
        val open = this.open.filter { it.space == space }.sortedBy { it.pin == null }
        fun walk(parent: Int, depth: Int) { for (t in open) if (above(t) == parent && t.id != parent && out.none { it.first === t }) { out += t to depth; walk(t.id, depth + 1) } }
        for (t in open) if (t.parent != 0 && open.none { it.id == t.parent }) t.parent = 0
        walk(0, 0)
        // A circle cannot come about here, but a damaged file must not hide a tab.
        for (t in open) if (out.none { it.first === t }) { t.parent = 0; out += t to 0 }
        return out
    }

    fun visited(t: Tab) { if (!t.private && Address.isWeb(t.url)) book.visited(t.url, t.title) }

    private fun forgetOld() {
        val day = System.currentTimeMillis() - 86_400_000
        closed.removeAll { it.time < day || it.url.isEmpty() }
        while (closed.size > 60) closed.removeAt(closed.size - 1)
    }

    /** What your computers may see: nothing private, and no site that is to be forgotten. */
    private fun share() {
        val gone = Prefs.forgetSites
        Shared.own(open.filter { t -> !t.private && Address.site(t.url).let { h -> gone.none { h == it || h.endsWith(".$it") } } }.mapNotNull { Shared.page(it.title, it.url) })
    }

    fun save() {
        share()
        val o = JSONObject().put("active", if (active.private) last[shown] else active.id).put("last", JSONArray(last.take(3)))
        o.put("open", JSONArray(open.filter { !it.private }.map { JSONObject().put("space", it.space).put("pin", it.pin ?: "").put("place", it.place).put("id", it.id).put("parent", it.parent).put("url", it.url).put("title", it.title).put("state", it.state ?: "").put("used", it.used) }))
        o.put("closed", JSONArray(closed.map { JSONObject().put("title", it.title).put("url", it.url).put("state", it.state ?: "").put("time", it.time).put("space", it.space) }))
        disk.execute { write(file, o.toString()) }
    }

    private fun write(f: AtomicFile, text: String) {
        val s = runCatching { f.startWrite() }.getOrNull() ?: return
        try { s.write(text.toByteArray()); f.finishWrite(s) } catch (_: java.io.IOException) { f.failWrite(s) }
    }
}
