package browser.constellations

import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.channels.FileChannel

/**
 * Films whose pieces are parts of an MP4 already, made into one ordinary MP4. Android's own writer knows few kinds of picture and sound
 * (no VP9, AV1 from Android 14 on, no Dolby); here nothing of them has to be understood: what describes them is copied as it is.
 */
object Fragments {
    private const val SCALE = 1000L // of the whole film; each track keeps its own clock
    private const val JUMP = 10L    // seconds. Where an insertion begins or ends, a site's clock can jump, or begin again.

    private class Ints { var a = IntArray(1024); var n = 0; operator fun plusAssign(x: Int) { if (n == a.size) a = a.copyOf(n * 2); a[n++] = x } }
    private class Box(val kind: String, val from: Int, val to: Int)
    private class Run(val file: FileChannel, val from: Long, val size: Long, val samples: Int, val described: Int, val seconds: Double) { var at = 0L }
    /** What a head says about one track of its file. */
    private class Head(val track: Track, val scale: Long, val described: Int, val kind: Int, val long: Int, val size: Int, val flags: Int)
    private class Track(val head: ByteArray, val scale: Long) {
        val described = ArrayList<ByteArray>()
        val long = Ints(); val size = Ints(); val shift = Ints(); val keys = Ints(); val runs = ArrayList<Run>()
        var begin = -1L; var end = 0L; var add = 0L; var skip = 0L
        /** How long something is to be seen: pictures out of their order can be shown later than the last of them is stored. */
        fun seen(): Long { var at = 0L; var most = 0L; for (i in 0 until long.n) { most = maxOf(most, at + shift.a[i] + long.a[i]); at += long.a[i] }; return most }
        /** Some writers don't know how long the last picture lasts and say nothing; then it is as long as the one before it. */
        fun last() { if (long.n > 1 && long.a[long.n - 1] == 0) { long.a[long.n - 1] = long.a[long.n - 2]; end += long.a[long.n - 1] } }
    }

    private val KINDS = setOf("ftyp", "styp", "moov", "moof", "sidx", "emsg", "free", "prft")
    fun isOne(f: File) = RandomAccessFile(f, "r").use { r -> r.length() > 8 && ByteArray(8).let { r.readFully(it); String(it, 4, 4, Charsets.ISO_8859_1) in KINDS } }

    private fun ByteArray.int(i: Int) = ByteBuffer.wrap(this, i, 4).int
    private fun ByteArray.long(i: Int) = ByteBuffer.wrap(this, i, 8).long
    private fun ByteArray.uint(i: Int) = int(i).toLong() and 0xFFFFFFFFL
    private fun broken(): Nothing = throw Stream.No("The site sent a damaged piece of this video")

    private fun boxes(b: ByteArray, from: Int, to: Int): List<Box> {
        val out = ArrayList<Box>(); var i = from
        while (i + 8 <= to) {
            val wide = b.int(i) == 1
            if (wide && i + 16 > to) broken()
            val n = when { wide -> b.long(i + 8); b.int(i) == 0 -> (to - i).toLong(); else -> b.uint(i) }
            if (n < (if (wide) 16 else 8) || n > to - i) broken()
            out += Box(String(b, i + 4, 4, Charsets.ISO_8859_1), i + if (wide) 16 else 8, i + n.toInt()); i += n.toInt()
        }
        return out
    }
    private fun List<Box>.one(kind: String) = find { it.kind == kind } ?: broken()
    private fun ByteArray.inside(x: Box) = boxes(this, x.from, x.to)
    private fun ByteArray.whole(x: Box) = box(x.kind, copyOfRange(x.from, x.to))

    private fun box(kind: String, vararg parts: ByteArray): ByteArray {
        val n = 8 + parts.sumOf { it.size }
        return ByteBuffer.allocate(n).putInt(n).put(kind.toByteArray(Charsets.ISO_8859_1)).apply { parts.forEach(::put) }.array()
    }
    /** A box that begins with its version and a row of numbers of 32 bits. */
    private fun table(kind: String, version: Int, vararg n: Int, rest: Ints? = null): ByteArray {
        val b = ByteBuffer.allocate(4 + 4 * (n.size + (rest?.n ?: 0))).putInt(version shl 24); n.forEach(b::putInt)
        rest?.let { for (i in 0 until it.n) b.putInt(it.a[i]) }
        return box(kind, b.array())
    }

    /** `from`: one file, or one with the picture and one with the sound. */
    fun join(from: List<File>, to: FileChannel, go: () -> Boolean) {
        val tracks = LinkedHashMap<String, Track>(); val open = ArrayList<RandomAccessFile>()
        fun check() { if (!go()) throw java.io.InterruptedIOException("stopped") }
        try {
            for (f in from) {
                val file = RandomAccessFile(f, "r").also { open += it }.channel
                val mine = HashSet<String>(); var heads = mapOf<Int, Head>(); var at = 0L
                val top = ByteBuffer.allocate(16)
                fun read(from: Long, n: Long): ByteArray { if (n > 64_000_000) broken(); return ByteArray(n.toInt()).also { b -> val w = ByteBuffer.wrap(b); while (w.hasRemaining()) if (file.read(w, from + w.position()) < 0) broken() } }
                while (at + 8 <= file.size()) {
                    check()
                    top.clear(); while (top.hasRemaining()) if (file.read(top, at + top.position()) < 0) break
                    val b = top.array(); val wide = b.int(0) == 1
                    val n = if (wide) b.long(8) else if (b.int(0) == 0) file.size() - at else b.uint(0)
                    val begin = at + if (wide) 16 else 8
                    if (n < begin - at || n > file.size() - at) broken()
                    when (String(b, 4, 4, Charsets.ISO_8859_1)) {
                        "moov" -> heads = heads(read(begin, at + n - begin), tracks, mine)
                        "moof" -> runs(read(begin, at + n - begin), at, file, heads)
                    }
                    at += n
                }
            }
            tracks.values.removeAll { it.runs.isEmpty() }
            tracks.values.forEach { it.last() }
            if (tracks.isEmpty()) throw Stream.No("This video can’t be saved")
            write(tracks.values.toList(), to, ::check)
        } finally { open.forEach { runCatching { it.close() } } }
    }

    private fun heads(b: ByteArray, tracks: MutableMap<String, Track>, mine: MutableSet<String>): Map<Int, Head> {
        val top = boxes(b, 0, b.size); val out = HashMap<Int, Head>()
        val usual = top.find { it.kind == "mvex" }?.let { b.inside(it) }.orEmpty().filter { it.kind == "trex" }.associate { b.int(it.from + 4) to it.from }
        val taken = HashSet<String>()
        for (t in top.filter { it.kind == "trak" }) {
            val trak = b.inside(t); val mdia = b.inside(trak.one("mdia"))
            val kind = mdia.one("hdlr").let { String(b, it.from + 8, 4, Charsets.ISO_8859_1) }
            // One picture and one sound. The file with the sound alone comes second and adds no picture.
            if (kind != "vide" && kind != "soun" || kind in tracks && kind !in mine || !taken.add(kind)) continue
            val stsd = b.inside(mdia.one("minf")).let { b.inside(it.one("stbl")) }.one("stsd")
            val kinds = boxes(b, stsd.from + 8, stsd.to)
            if (kinds.isEmpty()) broken()
            if (kinds.any { it.kind == "encv" || it.kind == "enca" }) throw Stream.No("This video is copy-protected and can’t be saved")
            val clock = mdia.one("mdhd").let { b.uint(it.from + if (b[it.from].toInt() == 1) 20 else 12) }
            if (clock <= 0) broken()
            val track = tracks.getOrPut(kind) { Track(b.copyOfRange(t.from, t.to), clock).also { it.skip = skipped(b, trak) } }; mine += kind
            val first = track.described.size
            track.described += kinds.map { b.whole(it) }
            val tkhd = trak.one("tkhd"); val id = b.int(tkhd.from + if (b[tkhd.from].toInt() == 1) 20 else 12); val x = usual[id]
            out[id] = Head(track, clock, first, x?.let { b.int(it + 8) } ?: 1, x?.let { b.int(it + 12) } ?: 0, x?.let { b.int(it + 16) } ?: 0, x?.let { b.int(it + 20) } ?: 0)
        }
        return out
    }
    /** How much of the track's beginning is not shown, in its own clock: what a sound needs to get going, or the picture's order. */
    private fun skipped(b: ByteArray, trak: List<Box>): Long {
        val e = trak.find { it.kind == "edts" }?.let { b.inside(it) }?.find { it.kind == "elst" } ?: return 0
        val wide = b[e.from].toInt() == 1
        for (i in 0 until b.int(e.from + 4)) { val at = e.from + 8 + i * if (wide) 20 else 12; if (at + (if (wide) 20 else 12) > e.to) break; val m = if (wide) b.long(at + 8) else b.int(at + 4).toLong(); if (m >= 0) return m }
        return 0
    }

    private fun runs(b: ByteArray, start: Long, file: FileChannel, heads: Map<Int, Head>) {
        var next = start + 8 + b.size + 8 // what has no place of its own lies behind the one before it
        for (f in boxes(b, 0, b.size).filter { it.kind == "traf" }) {
            val traf = b.inside(f); val tf = traf.one("tfhd"); val marks = b.int(tf.from); val h = heads[b.int(tf.from + 4)]
            var i = tf.from + 8; fun num() = b.int(i).also { i += 4 }
            if (marks and 1 != 0) i += 8 // counted from the beginning of a file we don't have: it is where this box is
            val kind = (if (marks and 2 != 0) num() else h?.kind ?: 1) - 1
            val long = if (marks and 8 != 0) num() else h?.long ?: 0; val size = if (marks and 16 != 0) num() else h?.size ?: 0; val flags = if (marks and 32 != 0) num() else h?.flags ?: 0
            val t = h?.track
            fun own(x: Long) = if (h == null) x else x / h.scale * h.track.scale + x % h.scale * h.track.scale / h.scale
            if (t != null) {
                val said = traf.find { it.kind == "tfdt" }?.let { if (b[it.from].toInt() == 1) b.long(it.from + 4) else b.uint(it.from + 4) }?.let(::own)
                if (t.begin < 0) { t.begin = said ?: 0; t.end = t.begin }
                var time = (said ?: (t.end - t.add)) + t.add
                if (time - t.end > JUMP * t.scale || t.end - time > t.scale / 2) { t.last(); t.add += t.end - time; time = t.end }
                // A gap belongs to the picture before it; where two lie over each other, the one before gets shorter.
                if (t.long.n > 0) { val was = t.long.a[t.long.n - 1]; val now = (was + time - t.end).coerceIn(0, Int.MAX_VALUE.toLong()).toInt(); t.long.a[t.long.n - 1] = now; t.end += now - was }
            }
            for (r in traf.filter { it.kind == "trun" }) {
                val m = b.int(r.from); val n = b.int(r.from + 4); i = r.from + 8
                val each = Integer.bitCount(m and 0xF00) * 4
                if (n < 0 || n.toLong() * each > r.to - i) broken()
                if (m and 1 != 0) next = start + num()
                val first = if (m and 4 != 0) num() else null
                var all = 0L; val begin = t?.end ?: 0
                for (k in 0 until n) {
                    val l = if (m and 0x100 != 0) num() else long; val s = if (m and 0x200 != 0) num() else size
                    val g = (if (m and 0x400 != 0) num() else flags).let { if (k == 0 && first != null) first else it }; val c = if (m and 0x800 != 0) num() else 0
                    if (l < 0 || s < 0) broken()
                    all += s
                    if (t != null) { val o = own(l.toLong()).toInt(); t.long += o; t.size += s; t.shift += own(c.toLong()).toInt(); if (g and 0x10000 == 0) t.keys += t.size.n; t.end += o }
                }
                if (next < 0 || next + all > file.size()) broken()
                if (t != null && n > 0) t.runs += Run(file, next, all, n, h.described + kind.coerceIn(0, t.described.size - 1 - h.described) + 1, begin.toDouble() / t.scale)
                next += all
            }
        }
    }

    private fun write(tracks: List<Track>, to: FileChannel, check: () -> Unit) {
        to.truncate(0); to.position(0)
        fun put(b: ByteArray) { val w = ByteBuffer.wrap(b); while (w.hasRemaining()) to.write(w) }
        put(box("ftyp", "isom".toByteArray(), byteArrayOf(0, 0, 2, 0), "isomiso2mp41".toByteArray()))
        val mdat = to.position(); val all = tracks.sumOf { t -> t.runs.sumOf { it.size } }
        put(ByteBuffer.allocate(16).putInt(1).put("mdat".toByteArray()).putLong(16 + all).array())
        // The earliest goes first, so that picture and sound lie beside each other.
        for (r in tracks.flatMap { it.runs }.sortedBy { it.seconds }) {
            r.at = to.position(); var done = 0L
            while (done < r.size) { check(); val n = r.file.transferTo(r.from + done, minOf(r.size - done, 1L shl 22), to); if (n <= 0) broken(); done += n }
        }
        if (to.position() != mdat + 16 + all) broken()
        // What the site's clock showed at the beginning counts only between the tracks.
        val base = tracks.minOf { (it.begin - it.skip) * SCALE / it.scale }.coerceAtLeast(0)
        var most = 0L
        val traks = tracks.mapIndexed { n, t ->
            val h = t.head; val trak = boxes(h, 0, h.size); val mdia = h.inside(trak.one("mdia")); val minf = h.inside(mdia.one("minf"))
            val late = ((t.begin - t.skip) * SCALE / t.scale - base).coerceAtLeast(0); val media = t.end - t.begin
            val skip = (t.skip - t.begin).coerceIn(0, media); val shown = ((t.seen() - skip) * SCALE + t.scale - 1) / t.scale; most = maxOf(most, late + shown)
            val tkhd = trak.one("tkhd"); val rest = h.copyOfRange(tkhd.from + if (h[tkhd.from].toInt() == 1) 36 else 24, tkhd.to) // layer, sound, turning, size
            val edits = ByteBuffer.allocate(8 + if (late > 0) 40 else 20).putInt(1 shl 24).putInt(if (late > 0) 2 else 1)
            if (late > 0) edits.putLong(late).putLong(-1).putInt(0x10000)
            edits.putLong(shown).putLong(skip).putInt(0x10000)
            val mdhd = mdia.one("mdhd"); val words = h.copyOfRange(mdhd.to - 4, mdhd.to)
            box("trak",
                box("tkhd", ByteBuffer.allocate(36).putInt(1 shl 24 or 3).putLong(0).putLong(0).putInt(n + 1).putInt(0).putLong(late + shown).array(), rest),
                box("edts", box("elst", edits.array())),
                box("mdia", box("mdhd", ByteBuffer.allocate(32).putInt(1 shl 24).putLong(0).putLong(0).putInt(t.scale.toInt()).putLong(media).array(), words), h.whole(mdia.one("hdlr")),
                    box("minf", *minf.filter { it.kind != "stbl" }.map { h.whole(it) }.toTypedArray(), places(t))))
        }
        val mvhd = ByteBuffer.allocate(112).putInt(1 shl 24).putLong(0).putLong(0).putInt(SCALE.toInt()).putLong(most).putInt(0x10000).putShort(0x100).putShort(0).putLong(0)
        for (x in intArrayOf(0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000)) mvhd.putInt(x)
        mvhd.putInt(108, tracks.size + 1)
        put(box("moov", box("mvhd", mvhd.array()), *traks.toTypedArray()))
    }

    private fun places(t: Track): ByteArray {
        /** The same number many times in a row is written once. */
        fun rows(x: Ints) = Ints().also { o -> var i = 0; while (i < x.n) { var k = i; while (k < x.n && x.a[k] == x.a[i]) k++; o += k - i; o += x.a[i]; i = k } }
        val times = rows(t.long); val shifts = rows(t.shift)
        val chunks = Ints(); var was = -1 to -1
        for ((i, r) in t.runs.withIndex()) { val now = r.samples to r.described; if (now != was) { chunks += i + 1; chunks += r.samples; chunks += r.described; was = now } }
        val at = ByteBuffer.allocate(8 + 8 * t.runs.size).putInt(0).putInt(t.runs.size).apply { t.runs.forEach { putLong(it.at) } }.array()
        return box("stbl", *listOfNotNull(
            box("stsd", ByteBuffer.allocate(8).putInt(0).putInt(t.described.size).array(), *t.described.toTypedArray()),
            table("stts", 0, times.n / 2, rest = times),
            if (shifts.n == 2 && shifts.a[1] == 0) null else table("ctts", 1, shifts.n / 2, rest = shifts),
            if (t.keys.n == t.size.n) null else table("stss", 0, t.keys.n, rest = t.keys),
            table("stsc", 0, chunks.n / 3, rest = chunks), table("stsz", 0, 0, t.size.n, rest = t.size), box("co64", at)).toTypedArray())
    }
}
