package browser.constellations

import android.content.Context
import android.util.AtomicFile
import org.json.JSONArray
import org.json.JSONObject
import org.mozilla.geckoview.GeckoSession
import java.io.File
import java.util.concurrent.Executors

/** One star. An empty address is the new tab page. */
class Tab(val id: Int, var parent: Int = 0, var url: String = "", var title: String = "", var state: String? = null) {
    var session: GeckoSession? = null
    var used = System.currentTimeMillis()
    var progress = 100
    var secure = false
    var canBack = false
    var canForward = false
    var playing = false
    var fromOutside = false
    /** Typed without "https://": the first load may offer the plain connection when it fails. */
    var guessed = false
    /** The page as it was last seen, for moving between tabs. Kept in memory only. */
    var picture: android.graphics.Bitmap? = null
    /** The page has drawn something. */
    var painted = false
    /** Until the engine has said how the connection is, the address says it. */
    val safe get() = if (session == null || progress < 100) url.startsWith("https:") else secure
    val isHome get() = url.isEmpty()
    val name get() = if (isHome) "New tab" else title.ifBlank { Address.site(url).ifEmpty { url } }
}

class Closed(val title: String, val url: String, val state: String?, val time: Long)
class Visit(val url: String, var title: String, var count: Int, var time: Long)

/** The open tabs, the closed ones of the last day, and visited pages. Kept in the app's own folder only. */
class Tabs(c: Context) {
    val open = ArrayList<Tab>()
    val closed = ArrayList<Closed>()
    val visits = LinkedHashMap<String, Visit>()
    var active: Tab
    private var next = 1
    private val file = AtomicFile(File(c.filesDir, "tabs.json"))
    private val visitFile = AtomicFile(File(c.filesDir, "visits.json"))
    private val disk = Executors.newSingleThreadExecutor()

    init {
        var chosen = 0
        read(file)?.let { o ->
            val list = o.optJSONArray("open") ?: JSONArray()
            for (i in 0 until list.length()) list.optJSONObject(i)?.let { t ->
                val tab = Tab(t.optInt("id"), t.optInt("parent"), t.optString("url"), t.optString("title"), t.optString("state").ifEmpty { null })
                tab.used = t.optLong("used")
                if (tab.id > 0 && open.none { it.id == tab.id }) { open += tab; next = maxOf(next, tab.id + 1) }
            }
            chosen = o.optInt("active")
            val gone = o.optJSONArray("closed") ?: JSONArray()
            for (i in 0 until gone.length()) gone.optJSONObject(i)?.let { closed += Closed(it.optString("title"), it.optString("url"), it.optString("state").ifEmpty { null }, it.optLong("time")) }
        }
        read(visitFile)?.optJSONArray("visits")?.let { l -> for (i in 0 until l.length()) l.optJSONObject(i)?.let { v -> visits[v.optString("url")] = Visit(v.optString("url"), v.optString("title"), v.optInt("count", 1), v.optLong("time")) } }
        forgetOld()
        active = open.find { it.id == chosen } ?: open.lastOrNull() ?: Tab(next++).also { open += it }
    }

    private fun read(f: AtomicFile) = runCatching { JSONObject(String(f.readFully())) }.getOrNull()

    /** A new tab: after its parent's last descendant, or at the end of the trail. */
    fun add(url: String = "", parent: Tab? = null): Tab {
        val t = Tab(next++, parent?.id ?: 0, url)
        val at = parent?.let { p -> tree().let { l -> val i = l.indexOfFirst { it.first === p }; l.drop(i + 1).takeWhile { it.second > l[i].second }.lastOrNull()?.first ?: p } }
        if (at == null) open += t else open.add(open.indexOf(at) + 1, t)
        return t
    }

    /** Takes a tab out; its children move up to its parent. Gives the tab to show next. */
    fun remove(t: Tab): Tab {
        val i = open.indexOf(t)
        if (!t.isHome) { closed.add(0, Closed(t.name, t.url, t.state, System.currentTimeMillis())); forgetOld() }
        open.forEach { if (it.parent == t.id) it.parent = t.parent }
        open.remove(t)
        if (open.isEmpty()) return add()
        return open.find { it.id == t.parent } ?: open[i.coerceIn(0, open.size - 1).let { if (it > 0 && i >= open.size) open.size - 1 else it }]
    }

    fun relight(c: Closed): Tab { closed.remove(c); return add(c.url).also { it.title = c.title; it.state = c.state } }

    /** In the order of the trail, with how deep each one hangs. */
    fun tree(): List<Pair<Tab, Int>> {
        val out = ArrayList<Pair<Tab, Int>>()
        fun walk(parent: Int, depth: Int) { for (t in open) if (t.parent == parent && t.id != parent && out.none { it.first === t }) { out += t to depth; walk(t.id, depth + 1) } }
        for (t in open) if (t.parent != 0 && open.none { it.id == t.parent }) t.parent = 0
        walk(0, 0)
        // A circle cannot come about here, but a damaged file must not hide a tab.
        for (t in open) if (out.none { it.first === t }) { t.parent = 0; out += t to 0 }
        return out
    }

    fun visited(url: String, title: String) {
        if (!Address.isWeb(url)) return
        val v = visits.remove(url)
        visits[url] = Visit(url, title.ifBlank { v?.title ?: "" }, (v?.count ?: 0) + 1, System.currentTimeMillis())
        while (visits.size > 800) visits.remove(visits.keys.first())
    }

    fun titled(url: String, title: String) { visits[url]?.title = title }

    fun suggest(typed: String, most: Int): List<Visit> {
        val words = typed.lowercase().split(' ').filter { it.isNotEmpty() }
        if (words.isEmpty()) return emptyList()
        return visits.values.filter { v -> val hay = "${v.url} ${v.title}".lowercase(); words.all { it in hay } }
            .sortedByDescending { v -> (if (Address.site(v.url).startsWith(words[0])) 1000 else 0) + (if (Address.path(v.url).isEmpty()) 50 else 0) + v.count * 10 - (System.currentTimeMillis() - v.time) / 86_400_000.0 }
            .take(most)
    }

    private fun forgetOld() {
        val day = System.currentTimeMillis() - 86_400_000
        closed.removeAll { it.time < day || it.url.isEmpty() }
        while (closed.size > 25) closed.removeAt(closed.size - 1)
    }

    fun save() {
        val o = JSONObject().put("active", active.id)
        o.put("open", JSONArray(open.map { JSONObject().put("id", it.id).put("parent", it.parent).put("url", it.url).put("title", it.title).put("state", it.state ?: "").put("used", it.used) }))
        o.put("closed", JSONArray(closed.map { JSONObject().put("title", it.title).put("url", it.url).put("state", it.state ?: "").put("time", it.time) }))
        val v = JSONObject().put("visits", JSONArray(visits.values.map { JSONObject().put("url", it.url).put("title", it.title).put("count", it.count).put("time", it.time) }))
        disk.execute { write(file, o.toString()); write(visitFile, v.toString()) }
    }

    private fun write(f: AtomicFile, text: String) {
        val s = runCatching { f.startWrite() }.getOrNull() ?: return
        try { s.write(text.toByteArray()); f.finishWrite(s) } catch (_: java.io.IOException) { f.failWrite(s) }
    }
}
