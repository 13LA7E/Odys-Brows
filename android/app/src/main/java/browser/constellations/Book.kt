package browser.constellations

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import java.util.concurrent.Executors

class Visit(val id: Long, val url: String, val title: String, val count: Int, val time: Long)
class Mark(val id: Long, val url: String, val title: String, val folder: String)

/** Visited pages and bookmarks, in a database in the app's own folder. Private tabs never get here. */
class Book(c: Context) : SQLiteOpenHelper(c, "book.db", null, 2) {
    private val disk = Executors.newSingleThreadExecutor()

    override fun onConfigure(db: SQLiteDatabase) { db.enableWriteAheadLogging() }
    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL("CREATE TABLE page (url TEXT PRIMARY KEY, title TEXT NOT NULL, count INTEGER NOT NULL, time INTEGER NOT NULL)")
        db.execSQL("CREATE TABLE visit (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, time INTEGER NOT NULL)")
        db.execSQL("CREATE INDEX visit_time ON visit (time)")
        db.execSQL("CREATE INDEX visit_url ON visit (url)")
        db.execSQL("CREATE TABLE mark (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, title TEXT NOT NULL, folder TEXT NOT NULL DEFAULT '', time INTEGER NOT NULL)")
        onUpgrade(db, 1, 2)
    }
    override fun onUpgrade(db: SQLiteDatabase, from: Int, to: Int) {
        if (from < 2) db.execSQL("CREATE TABLE login (id INTEGER PRIMARY KEY AUTOINCREMENT, origin TEXT NOT NULL, name TEXT NOT NULL, secret TEXT NOT NULL, mark TEXT NOT NULL, time INTEGER NOT NULL)")
    }

    /** Work on the database that nobody waits for. */
    fun later(work: SQLiteDatabase.() -> Unit) { disk.execute { runCatching { writableDatabase.work() }.onFailure { android.util.Log.e("Constellations", "The book could not be written", it) } } }
    private inline fun <T> list(sql: String, vararg with: String, row: (Cursor) -> T): List<T> = readableDatabase.rawQuery(sql, with).use { c -> ArrayList<T>(c.count).apply { while (c.moveToNext()) add(row(c)) } }

    fun visited(url: String, title: String, time: Long = System.currentTimeMillis(), count: Int = 1) = later {
        // The same page again within a few seconds is a step of the page itself, not a visit.
        if (count == 1 && rawQuery("SELECT 1 FROM visit WHERE url = ? AND time > ?", arrayOf(url, "${time - 5000}")).use { it.moveToFirst() }) return@later
        insert("visit", null, ContentValues().apply { put("url", url); put("time", time) })
        execSQL("INSERT INTO page VALUES (?, ?, ?, ?) ON CONFLICT(url) DO UPDATE SET count = count + excluded.count, time = excluded.time, title = CASE excluded.title WHEN '' THEN title ELSE excluded.title END", arrayOf<Any>(url, title, count, time))
    }
    fun titled(url: String, title: String) { if (title.isNotEmpty()) later { execSQL("UPDATE page SET title = ? WHERE url = ?", arrayOf(title, url)) } }

    private fun like(words: List<String>) = words.joinToString(" AND ") { "(p.url LIKE ? ESCAPE '\\' OR p.title LIKE ? ESCAPE '\\')" } to words.flatMap { w -> "%${w.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_")}%".let { listOf(it, it) } }.toTypedArray()
    private fun split(typed: String) = typed.lowercase().split(' ').filter { it.isNotEmpty() }.take(6)

    fun suggest(typed: String, most: Int): List<Visit> {
        val words = split(typed).ifEmpty { return emptyList() }
        val (where, with) = like(words)
        val now = System.currentTimeMillis()
        return list("SELECT url, title, count, time FROM page p WHERE $where ORDER BY count DESC, time DESC LIMIT 60", *with) { Visit(0, it.getString(0), it.getString(1), it.getInt(2), it.getLong(3)) }
            .sortedByDescending { v -> (if (Address.site(v.url).startsWith(words[0])) 1000 else 0) + (if (Address.path(v.url).isEmpty()) 50 else 0) + v.count.coerceAtMost(50) * 10 - (now - v.time) / 86_400_000.0 }.take(most)
    }

    /** Newest first; `before`: only what is older. */
    fun history(typed: String, before: Long, most: Int): List<Visit> {
        val (where, with) = like(split(typed))
        return list("SELECT v.id, v.url, p.title, p.count, v.time FROM visit v JOIN page p ON p.url = v.url WHERE v.time < $before ${if (where.isEmpty()) "" else "AND $where"} ORDER BY v.time DESC LIMIT $most", *with) { Visit(it.getLong(0), it.getString(1), it.getString(2), it.getInt(3), it.getLong(4)) }
    }

    private val tidy = "DELETE FROM page WHERE url NOT IN (SELECT url FROM visit)"
    fun forget(v: Visit) = later { delete("visit", "id = ?", arrayOf("${v.id}")); execSQL(tidy) }
    fun forgetSince(from: Long, until: Long = Long.MAX_VALUE) = later { execSQL("DELETE FROM visit WHERE time >= ? AND time < ?", arrayOf(from, until)); execSQL(tidy) }
    /** Every visit of a site and what belongs to it. */
    fun forgetSite(site: String) = later {
        val gone = rawQuery("SELECT url FROM page", null).use { c -> ArrayList<String>().apply { while (c.moveToNext()) c.getString(0).let { u -> val h = Address.site(u); if (h == site || h.endsWith(".$site")) add(u) } } }
        beginTransaction()
        try { for (u in gone) { delete("visit", "url = ?", arrayOf(u)); delete("page", "url = ?", arrayOf(u)) }; setTransactionSuccessful() } finally { endTransaction() }
    }

    fun marks(typed: String = ""): List<Mark> {
        val (where, with) = like(split(typed))
        return list("SELECT id, url, title, folder FROM mark p ${if (where.isEmpty()) "" else "WHERE $where"} ORDER BY folder COLLATE NOCASE, time DESC, url", *with) { Mark(it.getLong(0), it.getString(1), it.getString(2), it.getString(3)) }
    }
    fun marked(url: String) = list("SELECT id, url, title, folder FROM mark WHERE url = ?", url) { Mark(it.getLong(0), it.getString(1), it.getString(2), it.getString(3)) }.firstOrNull()
    /** Counts the changes made here, so that nobody has to look through all bookmarks to notice one. */
    @Volatile private var touched = 1
    private var latest = 0L
    fun mark(url: String, title: String, folder: String = "") {
        // The newest stands first, also of several made at once.
        latest = maxOf(System.currentTimeMillis(), latest + 1)
        writableDatabase.insert("mark", null, row(url, title.ifBlank { Address.site(url) }, folder, latest)); touched++
    }
    private fun row(url: String, title: String, folder: String, time: Long) = ContentValues().apply { put("url", url); put("title", title); put("folder", folder); put("time", time) }
    fun change(m: Mark, title: String, url: String, folder: String) { writableDatabase.update("mark", ContentValues().apply { put("title", title); put("url", url); put("folder", folder) }, "id = ?", arrayOf("${m.id}")); touched++ }
    fun unmark(m: Mark) { writableDatabase.delete("mark", "id = ?", arrayOf("${m.id}")); touched++ }

    // --- With your computers (M-03c). Only the thread that talks to them comes here. ---

    private var known: Marks? = null
    private var looked = 0
    private inline fun <T> whole(work: SQLiteDatabase.() -> T): T = writableDatabase.run { beginTransaction(); try { work().also { setTransactionSuccessful() } } finally { endTransaction() } }

    /** Work on what is known of the bookmarks. In one transaction the list is looked at, changed and written down with it. */
    fun <T> withMarks(work: (Marks) -> T): T = try { whole {
        val m = known ?: read().also { known = it; looked = 0 }
        val now = touched
        if (looked != now) { m.local(entries().map { it.second }, System.currentTimeMillis()); looked = now }
        val got = work(m)
        write(m)
        got
    } } catch (e: Exception) { known = null; throw e }

    /** Bookmarks as they are shared. One with an address that isn't stays as it is. */
    private fun entries() = list("SELECT id, url, title, folder, time FROM mark ORDER BY time DESC, url, id") { c -> Marks.entry(c.getString(1), c.getString(2), c.getString(3), c.getLong(4))?.let { c.getLong(0) to it } }.filterNotNull()

    private fun SQLiteDatabase.read(): Marks {
        execSQL("CREATE TABLE IF NOT EXISTS mark_known (id TEXT PRIMARY KEY, changed INTEGER NOT NULL, seq INTEGER NOT NULL, via TEXT NOT NULL, url TEXT, title TEXT, folder TEXT, added INTEGER, base TEXT)")
        execSQL("CREATE TABLE IF NOT EXISTS mark_state (name TEXT PRIMARY KEY, value TEXT NOT NULL, n INTEGER NOT NULL)")
        val state = list("SELECT name, value, n FROM mark_state") { Triple(it.getString(0), it.getString(1), it.getLong(2)) }
        val own = state.find { it.first == "own" }
        return Marks(own?.second ?: Merge.hash("${java.util.UUID.randomUUID()}"), own?.third ?: 0).apply {
            for ((name, epoch, n) in state) if (name != "own") haves[name.removePrefix("have ")] = Merge.At(epoch, n)
            list("SELECT id, changed, seq, via, url, title, folder, added, base FROM mark_known") { c ->
                val id = c.getString(0)
                recs[id] = Marks.Rec(c.getLong(1), c.getLong(2), c.getString(3), if (c.isNull(4)) null else Marks.Entry(c.getString(4), c.getString(5), c.getString(6), c.getLong(7)))
                if (!c.isNull(8)) base[id] = c.getString(8)
            }
        }
    }

    private fun SQLiteDatabase.write(m: Marks) {
        if (m.dirty.isNotEmpty()) {
            // Only what differs is touched: a page may be showing the list.
            val live = m.live().associateBy { it.url }.toMutableMap()
            for ((id, e) in entries()) { val to = live.remove(e.url); if (to == null) delete("mark", "id = ?", arrayOf("$id")) else if (to != e) update("mark", row(to.url, to.title, to.folder, to.added), "id = ?", arrayOf("$id")) }
            for (e in live.values) insertOrThrow("mark", null, row(e.url, e.title, e.folder, e.added))
            m.shown()
            for (id in m.dirty) {
                val r = m.recs[id]
                if (r == null) delete("mark_known", "id = ?", arrayOf(id))
                else execSQL("INSERT OR REPLACE INTO mark_known VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)", arrayOf<Any?>(id, r.changed, r.seq, r.via, r.mark?.url, r.mark?.title, r.mark?.folder, r.mark?.added, m.base[id]))
            }
            m.dirty.clear()
        }
        val state = listOf(Triple("own", m.epoch, m.top)) + m.haves.map { (peer, at) -> Triple("have $peer", at.epoch, at.n) }
        if (list("SELECT name, value, n FROM mark_state") { Triple(it.getString(0), it.getString(1), it.getLong(2)) }.toSet() != state.toSet()) {
            delete("mark_state", null, null)
            for ((name, epoch, n) in state) execSQL("INSERT INTO mark_state VALUES (?, ?, ?)", arrayOf<Any>(name, epoch, n))
        }
    }

    fun <T> withVisits(work: (Visits) -> T): T = whole { work(Visits(this) { url -> val h = Address.site(url); Prefs.forgetSites.any { h == it || h.endsWith(".$it") } }) }

    private var noted: Pair<Set<String>, Boolean>? = null
    /** With a computer, changes are noted; without one nothing is, and what was is gone. Who clears the history on closing doesn't share it: that would clear it everywhere. */
    fun shareWith(computers: Set<String>, visits: Boolean) {
        if (noted == computers to visits) return
        whole { if (computers.isNotEmpty() && visits) Visits.share(this, computers) else Visits.unshare(this) }
        if (computers.isEmpty()) { whole { execSQL("DROP TABLE IF EXISTS mark_known"); execSQL("DROP TABLE IF EXISTS mark_state") }; known = null } else withMarks { it.keepOnly(computers) }
        noted = computers to visits
    }

    /** The addresses of a bookmarks file that any browser writes (`<A HREF="…">name</A>`), with their folders. Gives how many are new. */
    fun importMarks(html: String): Int {
        val have = marks().map { it.url }.toHashSet()
        val folders = ArrayList<String>()
        var name = ""
        var added = 0
        val now = System.currentTimeMillis()
        val db = writableDatabase
        db.beginTransaction()
        try {
            for (m in Regex("<h3[^>]*>(.*?)</h3>|<dl|</dl|<a\\s[^>]*?href\\s*=\\s*\"([^\"]*)\"[^>]*>(.*?)</a>", setOf(RegexOption.IGNORE_CASE, RegexOption.DOT_MATCHES_ALL)).findAll(html)) {
                val t = m.value.lowercase()
                when {
                    t.startsWith("<h3") -> name = plain(m.groupValues[1])
                    t.startsWith("<dl") -> { folders += name; name = "" }
                    t.startsWith("</dl") -> folders.removeLastOrNull()
                    else -> { val url = plain(m.groupValues[2]); if (Address.isWeb(url) && have.add(url)) { db.insert("mark", null, row(url, plain(m.groupValues[3]).take(300).ifBlank { Address.site(url) }, folders.lastOrNull { it.isNotEmpty() } ?: "", now - added)); added++ } }
                }
            }
            db.setTransactionSuccessful()
        } finally { db.endTransaction() }
        touched++
        return added
    }
    private fun plain(html: String) = android.text.Html.fromHtml(html, android.text.Html.FROM_HTML_MODE_COMPACT).toString().trim()

    fun marksFile(): String {
        val q = android.text.TextUtils::htmlEncode
        val out = StringBuilder("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n")
        for ((folder, all) in marks().groupBy { it.folder }) {
            if (folder.isNotEmpty()) out.append("<DT><H3>${q(folder)}</H3>\n<DL><p>\n")
            for (m in all) out.append("<DT><A HREF=\"${q(m.url)}\">${q(m.title)}</A>\n")
            if (folder.isNotEmpty()) out.append("</DL><p>\n")
        }
        return out.append("</DL><p>\n").toString()
    }
}
