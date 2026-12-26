package browser.constellations

import java.security.MessageDigest
import java.util.Base64

/**
 * How two devices bring each other up to date (M-03c, `docs/SYNC.md`). The same rules as `app/sync/src/parts.rs` and
 * `marks.rs`; `MergeTest` and the tests there read the same examples. Nothing in this file needs Android.
 */
object Merge {
    /** Changes in one message, and roughly how many characters of text they may have. */
    const val MOST = 400
    const val MOST_TEXT = 1_500_000
    /** The largest time a device may name. */
    const val LATEST = 9_000_000_000_000

    /** Where a numbering has got to: which one, and the number. */
    data class At(val epoch: String, val n: Long)
    /** What one side says. `items` is null while it isn't known how far the other has read. */
    class Part<T>(val epoch: String, val have: At, val from: Long, val upto: Long, val items: List<T>?)

    /** Something with numbered changes. A store that was lost and began anew has another epoch and is told everything again. */
    interface Store<T> {
        val epoch: String
        val top: Long
        /** How far `peer` was read. */
        fun have(peer: String): At?
        /** The changes after `from` and up to which number they go; without those that came from the epoch `via`. */
        fun since(from: Long, via: String): Pair<List<T>, Long>
        /** Takes what came from `peer` and how far that goes. True: something is different now. */
        fun take(peer: String, at: At, items: List<T>): Boolean
    }

    /** What to tell `peer`, who has read as far as `theirs`. */
    fun <T> ask(s: Store<T>, peer: String, theirs: At?): Part<T> {
        val have = s.have(peer) ?: At("", 0)
        if (theirs == null) return Part(s.epoch, have, 0, 0, null)
        val from = if (theirs.epoch == s.epoch) theirs.n.coerceIn(0, s.top) else 0
        val (items, upto) = s.since(from, have.epoch)
        return Part(s.epoch, have, from, upto, items)
    }
    /** Nothing may be skipped, and nothing old needs to be read again. */
    fun <T> hear(s: Store<T>, peer: String, p: Part<T>): Boolean {
        val before = s.have(peer)?.takeIf { it.epoch == p.epoch }?.n
        if (p.items == null || p.items.size > MOST || p.from > (before ?: 0) || before != null && before >= p.upto) return false
        return s.take(peer, At(p.epoch, p.upto), p.items)
    }

    /** An id or epoch from elsewhere. */
    fun plain(s: String) = s.length in 1..40 && s.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '-' || it == '_' }
    private fun space(c: Char) = c in '\u0009'..'\u000d' || c == ' ' || c == '\u0085' || c == '\u00a0' || c == '\u1680' || c in '\u2000'..'\u200a' || c == '\u2028' || c == '\u2029' || c == '\u202f' || c == '\u205f' || c == '\u3000'
    /** One plain line of at most `most` signs, without those that turn the direction of writing. */
    fun clean(text: String, most: Int): String {
        val b = StringBuilder()
        for (c in text) when {
            c.isISOControl() || space(c) -> if (b.isNotEmpty() && b.last() != ' ') b.append(' ')
            c in '\u200b'..'\u200f' || c in '\u202a'..'\u202e' || c in '\u2066'..'\u2069' -> {}
            else -> b.append(c)
        }
        val s = b.toString().removeSuffix(" ")
        return if (s.codePointCount(0, s.length) <= most) s else s.substring(0, s.offsetByCodePoints(0, most))
    }
    /** Whether an address is shared at all: plain ones on the web, without a name and password. */
    fun shared(url: String): Boolean {
        if (!url.startsWith("https://") && !url.startsWith("http://") || url.length > 4096 || url.toByteArray().size > 4096 || url.any { it.isISOControl() || space(it) }) return false
        val host = url.substringAfter("://").split('/', '?', '#')[0]
        return host.isNotEmpty() && '@' !in host && '\\' !in host
    }
    fun hash(text: String): String = Base64.getUrlEncoder().withoutPadding().encodeToString(MessageDigest.getInstance("SHA-256").digest(text.toByteArray()).copyOf(16))
    /** As the computer compares texts: by their bytes. */
    fun compare(a: String, b: String): Int {
        val x = a.toByteArray(); val y = b.toByteArray()
        for (i in 0 until minOf(x.size, y.size)) if (x[i] != y[i]) return (x[i].toInt() and 255) - (y[i].toInt() and 255)
        return x.size - y.size
    }
}

/**
 * What is known of the bookmarks besides the list itself: when what changed, and what the list was when it was looked at
 * last (`base`). A bookmark is known by its address; the later change wins, and a deletion is a change like others. Of a
 * deleted one only a hash of its address is kept. `dirty` and `Book` keep all of this in the database.
 */
class Marks(override val epoch: String, override var top: Long = 0) : Merge.Store<Marks.Change> {
    data class Entry(val url: String, val title: String, val folder: String, val added: Long) {
        fun text() = "$url\t$title\t$folder\t$added"
        fun id() = Merge.hash(url)
        fun stamp() = Merge.hash(text())
    }
    /** `mark` is null for a deletion. */
    class Change(val id: String, val changed: Long, val mark: Entry?)
    class Rec(val changed: Long, val seq: Long, val via: String, val mark: Entry?)
    /** A computer wants to delete many at once. */
    data class Asked(val device: String, val ids: List<Pair<String, Long>>)

    val recs = HashMap<String, Rec>()
    val base = HashMap<String, String>()
    val haves = HashMap<String, Merge.At>()
    val dirty = HashSet<String>()
    /** Waits for the owner's answer. After a restart the computer brings it again. */
    var asked: Asked? = null
    private var allowed: String? = null

    private fun put(id: String, changed: Long, via: String, mark: Entry?) { recs[id] = Rec(changed, ++top, via, mark); dirty += id }

    /** Looks at the list and notes what was changed there. */
    fun local(list: List<Entry>, now: Long) {
        // At the very start nobody knows when something was changed; when it was made is the best guess.
        val first = recs.isEmpty() && base.isEmpty()
        val there = HashSet<String>()
        for (m in list) {
            val id = m.id(); val stamp = m.stamp()
            if (!there.add(id) || base[id] == stamp) continue
            base[id] = stamp; dirty += id
            val old = recs[id]
            // Always later than what it replaces, even if that came from a clock that is ahead.
            if (old?.mark != m) put(id, if (old != null) maxOf(now, old.changed + 1) else if (first) m.added else now, "", m)
        }
        for (id in base.keys - there) {
            base.remove(id); dirty += id
            recs[id]?.let { if (it.mark != null) put(id, maxOf(now, it.changed + 1), "", null) }
        }
    }
    /** The list is now what `live` said. */
    fun shown() { for ((id, r) in recs) { val s = r.mark?.stamp(); if (base[id] != s) { if (s == null) base.remove(id) else base[id] = s; dirty += id } } }
    fun live() = recs.values.mapNotNull { it.mark }.sortedWith { a, b -> if (a.added != b.added) b.added.compareTo(a.added) else Merge.compare(a.url, b.url) }

    /** The owner's answer to `asked`: delete them here too, or keep them everywhere. */
    fun decide(delete: Boolean, now: Long) {
        val a = asked ?: return
        asked = null
        if (delete) allowed = a.device
        else for ((id, changed) in a.ids) recs[id]?.mark?.let { put(id, maxOf(now, changed + 1), "", it) }
    }
    fun keepOnly(devices: Set<String>) { haves.keys.retainAll(devices); if (asked?.let { it.device !in devices } == true) asked = null }

    override fun have(peer: String) = haves[peer]
    override fun since(from: Long, via: String): Pair<List<Change>, Long> {
        val items = ArrayList<Change>(); var text = 0
        for ((id, r) in recs.entries.filter { it.value.seq > from }.sortedBy { it.value.seq }) {
            if (items.size >= Merge.MOST || text > Merge.MOST_TEXT) return items to r.seq - 1
            if (r.via == via && via.isNotEmpty()) continue
            items += Change(id, r.changed, r.mark); text += r.mark?.let { it.url.length + it.title.length } ?: 0
        }
        return items to top
    }
    override fun take(peer: String, at: Merge.At, items: List<Change>): Boolean {
        val better = items.filter { i -> recs[i.id].let { it == null || wins(i.changed, i.mark, it.changed, it.mark) } }
        val live = recs.values.count { it.mark != null }
        val gone = better.filter { it.mark == null && recs[it.id]?.mark != null }.map { it.id to it.changed }
        if (gone.size > MANY && gone.size * 4 > live && allowed != peer) { val a = Asked(peer, gone); val new = asked != a; asked = a; return new }
        allowed = null
        if (asked?.device == peer) asked = null
        var room = KEEP - live
        for (i in better) { if (i.mark != null && recs[i.id]?.mark == null && room-- <= 0) continue; put(i.id, i.changed, at.epoch, i.mark) }
        // Only a very long list of deletions is cut, the oldest first.
        val old = recs.entries.filter { it.value.mark == null }
        if (old.size > KEEP) for (e in old.sortedBy { it.value.seq }.take(old.size - KEEP).map { it.key }) { recs.remove(e); base.remove(e); dirty += e }
        haves[peer] = at
        return better.isNotEmpty()
    }

    companion object {
        /** Bookmarks, and separately deletions that are remembered. */
        const val KEEP = 20_000
        /** More deletions than this at once, and more than a quarter of all: the owner is asked. */
        const val MANY = 20

        /** Null for what is not shared: anything but plain web addresses. */
        fun entry(url: String, title: String, folder: String, added: Long) =
            if (Merge.shared(url) && added in 0..Merge.LATEST) Entry(url, Merge.clean(title, 300), Merge.clean(folder, 80), added) else null

        /** Which of two versions stays, whichever came first: the later one, then a deletion, then the larger text. */
        fun wins(changed: Long, mark: Entry?, before: Long, old: Entry?): Boolean = when {
            changed != before -> changed > before
            mark == null || old == null -> mark == null && old != null
            else -> Merge.compare(mark.text(), old.text()) > 0
        }
    }
}
