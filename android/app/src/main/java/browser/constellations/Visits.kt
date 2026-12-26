package browser.constellations

import android.database.sqlite.SQLiteDatabase

/**
 * Visits on several devices (M-03c): the phone's half of `app/history/src/shared.rs`, with the same tables. While there
 * is a computer, triggers note every change of the history, whoever makes it. A visit is known by a random number; of a
 * forgotten one only that number is kept. The same address in the same second is the same visit, even with two numbers.
 *
 * Each use belongs in one transaction. `hidden`: sites that are neither told nor taken.
 */
class Visits(private val db: SQLiteDatabase, private val hidden: (String) -> Boolean = { false }) : Merge.Store<Visits.Change> {
    /** `url` is null if it was forgotten. */
    class Change(val id: String, val changed: Long, val time: Long, val url: String?, val title: String)

    private fun number(sql: String, vararg with: String): Long? = db.rawQuery(sql, with).use { if (it.moveToFirst() && !it.isNull(0)) it.getLong(0) else null }

    override val epoch get() = db.rawQuery("SELECT value FROM shared_state WHERE name = 'epoch'", null).use { it.moveToFirst(); it.getString(0)!! }
    override val top get() = number("SELECT seq FROM sqlite_sequence WHERE name = 'shared'") ?: 0
    override fun have(peer: String) = db.rawQuery("SELECT epoch, upto FROM shared_have WHERE peer = ?", arrayOf(peer)).use { if (it.moveToFirst()) Merge.At(it.getString(0), it.getLong(1)) else null }

    override fun since(from: Long, via: String): Pair<List<Change>, Long> {
        val old = System.currentTimeMillis() - RECENT
        val out = ArrayList<Change>(); var upto = from
        val seen = db.rawQuery("SELECT s.seq, s.id, s.changed, s.time, s.gone, s.via, v.url, s.title FROM shared s LEFT JOIN visit v ON v.id = s.visit WHERE s.seq > $from ORDER BY s.seq LIMIT ${Merge.MOST}", null).use { c ->
            while (c.moveToNext()) {
                upto = c.getLong(0)
                val gone = c.getInt(4) == 1; val url = c.getString(6)
                if (via.isNotEmpty() && c.getString(5) == via || !gone && (c.getLong(3) < old || url == null || !Merge.shared(url) || hidden(url))) continue
                out += Change(c.getString(1), c.getLong(2), c.getLong(3), if (gone) null else url, Merge.clean(c.getString(7), 200))
            }
            c.count
        }
        return out to if (seen < Merge.MOST) maxOf(upto, top) else upto
    }

    override fun take(peer: String, at: Merge.At, items: List<Change>): Boolean {
        var new = false
        db.execSQL("INSERT OR REPLACE INTO shared_state VALUES ('quiet', '1')")
        var room = MOST - number("SELECT COUNT(*) FROM shared")!!
        for (i in items) {
            class Line(val visit: Long?, val changed: Long, val gone: Boolean, val title: String)
            val there = db.rawQuery("SELECT visit, changed, gone, title FROM shared WHERE id = ?", arrayOf(i.id)).use { if (it.moveToFirst()) Line(if (it.isNull(0)) null else it.getLong(0), it.getLong(1), it.getInt(2) == 1, it.getString(3)) else null }
            if (there?.gone == true || i.url != null && hidden(i.url)) continue
            if (there == null && room-- <= 0) continue
            fun line(visit: Long?, title: String) = db.execSQL("INSERT OR REPLACE INTO shared (id, visit, time, title, changed, via, gone) VALUES (?, ?, ?, ?, ?, ?, ?)", arrayOf<Any?>(i.id, visit, if (i.url == null) 0 else i.time, title, i.changed, at.epoch, if (i.url == null) 1 else 0))
            if (i.url == null) {
                there?.visit?.let { v ->
                    db.execSQL("DELETE FROM visit WHERE id = ?", arrayOf<Any?>(v))
                    // Its other numbers go too, and everyone is told.
                    db.execSQL("INSERT OR REPLACE INTO shared (id, visit, time, title, changed, via, gone) SELECT id, NULL, 0, '', MAX(?, changed + 1), '', 1 FROM shared WHERE visit = ? AND id <> ?", arrayOf<Any?>(i.changed, v, i.id))
                }
                line(null, "")
            } else if (there == null) {
                val same = number("SELECT id FROM visit WHERE url = ? AND time / 1000 = ${i.time / 1000} ORDER BY id LIMIT 1", i.url)
                if (same == null) {
                    db.execSQL("INSERT INTO visit (url, time) VALUES (?, ?)", arrayOf<Any?>(i.url, i.time))
                    line(number("SELECT last_insert_rowid()"), i.title)
                    db.execSQL("INSERT INTO page VALUES (?1, ?2, 1, ?3) ON CONFLICT(url) DO UPDATE SET count = count + 1, title = CASE WHEN ?2 <> '' AND (title = '' OR ?3 >= time) THEN ?2 ELSE title END, time = MAX(time, ?3)", arrayOf<Any?>(i.url, i.title, i.time))
                } else {
                    val best = db.rawQuery("SELECT title, changed FROM shared WHERE visit = $same ORDER BY changed DESC LIMIT 1", null).use { if (it.moveToFirst()) it.getString(0) to it.getLong(1) else "" to 0L }
                    val wins = i.title.isNotEmpty() && (i.changed > best.second || i.changed == best.second && Merge.compare(i.title, best.first) > 0)
                    if (wins) db.execSQL("UPDATE shared SET title = ? WHERE visit = ?", arrayOf<Any?>(i.title, same))
                    line(same, if (wins) i.title else best.first)
                }
            } else {
                if (there.visit == null || i.title.isEmpty() || i.changed < there.changed || i.changed == there.changed && Merge.compare(i.title, there.title) <= 0) continue
                db.execSQL("UPDATE shared SET title = ? WHERE visit = ?", arrayOf<Any?>(i.title, there.visit))
                line(there.visit, i.title)
                // What the page is called now is what its newest visit says.
                db.execSQL("UPDATE page SET title = ?1 WHERE url = ?2 AND ?3 = (SELECT id FROM visit WHERE url = ?2 ORDER BY time DESC, id DESC LIMIT 1)", arrayOf<Any?>(i.title, i.url, there.visit))
            }
            new = true
        }
        if (items.any { it.url == null }) db.execSQL("DELETE FROM page WHERE url NOT IN (SELECT url FROM visit)")
        db.execSQL("INSERT OR REPLACE INTO shared_have VALUES (?, ?, ?)", arrayOf<Any?>(peer, at.epoch, at.n))
        db.execSQL("DELETE FROM shared_state WHERE name = 'quiet'")
        return new
    }

    companion object {
        private const val DAY = 86_400_000L
        /** Older visits are not sent. */
        const val RECENT = 90 * DAY
        /** More are not taken from computers: one that is not itself any more must not fill the phone. */
        private const val MOST = 200_000L
        /** So long a computer can be away and still hears what was forgotten. */
        private const val REMEMBERED = 365 * DAY
        private const val NOW = "CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)"

        private fun there(db: SQLiteDatabase) = db.rawQuery("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'shared'", null).use { it.moveToFirst() }

        /** From now on changes are noted. The visits of the last 90 days count as new to every computer. */
        fun share(db: SQLiteDatabase, computers: Set<String>) {
            if (!there(db)) {
                // `seq` numbers the changes: a changed line is written anew and gets the next number, and none is given twice.
                val line = "INSERT OR REPLACE INTO shared (id, visit, time, title, changed, via, gone)"
                val quiet = "(SELECT value FROM shared_state WHERE name = 'quiet') IS NULL"
                val titled = "$line SELECT id, visit, time, NEW.title, MAX($NOW, changed + 1), '', 0 FROM shared WHERE visit = (SELECT id FROM visit WHERE url = NEW.url ORDER BY time DESC, id DESC LIMIT 1) AND title <> NEW.title"
                for (sql in listOf(
                    "CREATE TABLE shared (seq INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, visit INTEGER, time INTEGER NOT NULL, title TEXT NOT NULL, changed INTEGER NOT NULL, via TEXT NOT NULL, gone INTEGER NOT NULL)",
                    "CREATE INDEX shared_visit ON shared (visit)",
                    "CREATE TABLE shared_state (name TEXT PRIMARY KEY, value TEXT NOT NULL)",
                    "CREATE TABLE shared_have (peer TEXT PRIMARY KEY, epoch TEXT NOT NULL, upto INTEGER NOT NULL)",
                    "INSERT INTO shared_state VALUES ('epoch', lower(hex(randomblob(12))))",
                    // A visit is written before its page. If the page is known, so is its title; otherwise that comes in a moment.
                    "CREATE TRIGGER shared_new AFTER INSERT ON visit WHEN (NEW.url LIKE 'https://%' OR NEW.url LIKE 'http://%') AND $quiet BEGIN $line VALUES (lower(hex(randomblob(12))), NEW.id, NEW.time, IFNULL((SELECT title FROM page WHERE url = NEW.url), ''), $NOW, '', 0); END",
                    "CREATE TRIGGER shared_page AFTER INSERT ON page WHEN NEW.title <> '' AND $quiet BEGIN $titled; END",
                    "CREATE TRIGGER shared_title AFTER UPDATE OF title ON page WHEN NEW.title <> OLD.title AND $quiet BEGIN $titled; END",
                    "CREATE TRIGGER shared_gone AFTER DELETE ON visit WHEN $quiet BEGIN $line SELECT id, NULL, 0, '', MAX($NOW, changed + 1), '', 1 FROM shared WHERE visit = OLD.id; END",
                    "INSERT INTO shared (id, visit, time, title, changed, via, gone) SELECT lower(hex(randomblob(12))), v.id, v.time, IFNULL(p.title, ''), v.time, '', 0 FROM visit v LEFT JOIN page p ON p.url = v.url WHERE v.time >= ${System.currentTimeMillis() - RECENT} AND (v.url LIKE 'https://%' OR v.url LIKE 'http://%') ORDER BY v.time, v.id",
                )) db.execSQL(sql)
            }
            db.execSQL("DELETE FROM shared WHERE gone = 1 AND changed < ${System.currentTimeMillis() - REMEMBERED}")
            db.execSQL("DELETE FROM shared_have WHERE peer NOT IN (${computers.joinToString { "?" }})", computers.toTypedArray())
        }

        /** There is no computer any more, or this phone clears its history: nothing is noted, and what was is gone. */
        fun unshare(db: SQLiteDatabase) {
            for (t in listOf("shared_new", "shared_page", "shared_title", "shared_gone")) db.execSQL("DROP TRIGGER IF EXISTS $t")
            for (t in listOf("shared", "shared_state", "shared_have")) db.execSQL("DROP TABLE IF EXISTS $t")
        }
    }
}
