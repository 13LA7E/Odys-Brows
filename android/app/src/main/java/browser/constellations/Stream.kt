package browser.constellations

import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMuxer
import java.io.File
import java.net.URL
import java.nio.ByteBuffer

/** Videos that a site sends in many small pieces (HLS), as most do: reading their lists, and making one MP4 file of the pieces. */
object Stream {
    class Quality(val name: String, val url: String, val sound: String, val height: Int, val rate: Long)
    class Key(val url: String, val iv: ByteArray?)
    /** `head`: what has to stand before it, where pieces don't describe themselves. It can change on the way, at an insertion. */
    class Piece(val url: String, val from: Long, val size: Long, val key: Key?, val number: Long, val seconds: Double, val head: Piece? = null)
    class Reel(val pieces: List<Piece>) { val seconds get() = pieces.sumOf { it.seconds } }
    /** Can't be saved, and why, in words for the owner. */
    class No(words: String) : java.io.IOException(words)

    /** What stands behind a line's name: BANDWIDTH=1280000,CODECS="a,b". */
    fun marks(line: String): Map<String, String> = Regex("([A-Z0-9-]+)=(\"[^\"]*\"|[^,]*)").findAll(line.substringAfter(':')).associate { it.groupValues[1] to it.groupValues[2].trim('"') }
    private fun at(base: String, url: String) = URL(URL(base), url).toString().also { if (!Address.isWeb(it) || Address.atHome(it) && !Address.atHome(base)) throw No("This video can’t be saved") }
    /** Of several streams the one that is as long as the film that plays: a banner's or a preview's is not. Without a match, the first as before. `long` in seconds, 0 where nobody knows. */
    fun <T> fitting(all: List<Pair<T, Double>>, long: Double): T? =
        (if (long <= 0) null else all.filter { it.second > 0 && kotlin.math.abs(it.second - long) <= maxOf(3.0, long * .03) }.minByOrNull { kotlin.math.abs(it.second - long) })?.first ?: all.firstOrNull()?.first
    fun isList(text: String) = text.trimStart('\uFEFF', ' ', '\n', '\r').startsWith("#EXTM3U")

    /** The sizes a video comes in, the best first; empty when `text` is not such a choice but the pieces themselves. */
    fun choices(text: String, base: String): List<Quality> {
        val lines = text.lines().map(String::trim)
        val sounds = lines.filter { it.startsWith("#EXT-X-MEDIA:") }.map(::marks).filter { it["TYPE"] == "AUDIO" }
        val out = ArrayList<Quality>()
        for ((i, l) in lines.withIndex()) if (l.startsWith("#EXT-X-STREAM-INF:")) {
            val m = marks(l)
            val url = lines.drop(i + 1).firstOrNull { it.isNotEmpty() && !it.startsWith("#") } ?: continue
            val high = m["RESOLUTION"]?.substringAfter('x')?.toIntOrNull() ?: 0
            val wide = m["RESOLUTION"]?.substringBefore('x')?.toIntOrNull() ?: 0
            val short = if (wide in 1 until high) wide else high // a film that stands is named by its width
            val rate = m["BANDWIDTH"]?.toLongOrNull() ?: 0
            // With its own sound the pieces of the picture have none; a group without an address is in the pieces already.
            val own = m["AUDIO"]?.let { g -> sounds.filter { it["GROUP-ID"] == g }.let { s -> s.find { it["DEFAULT"] == "YES" } ?: s.firstOrNull() } }?.get("URI")
            out += Quality(if (short > 0) "${short}p" else if (rate > 0) "${rate / 1000} kbit/s" else "As it comes", at(base, url), own?.let { at(base, it) } ?: "", short, rate)
        }
        return out.sortedWith(compareByDescending<Quality> { it.height }.thenByDescending { it.rate }).distinctBy { it.name }
    }

    /** The pieces, in their order. */
    fun reel(text: String, base: String): Reel {
        if (!isList(text)) throw No("This video can’t be saved")
        val lines = text.lines().map(String::trim)
        if (lines.none { it == "#EXT-X-ENDLIST" }) throw No("This is a live broadcast; only finished videos can be saved")
        var key: Key? = null; var head: Piece? = null; var seconds = 0.0
        var number = lines.find { it.startsWith("#EXT-X-MEDIA-SEQUENCE:") }?.substringAfter(':')?.toLongOrNull() ?: 0
        var from = -1L; var size = -1L; var next = 0L
        fun range(s: String) { size = s.substringBefore('@').toLongOrNull() ?: throw No("This video can’t be saved"); from = s.substringAfter('@', "").toLongOrNull() ?: next }
        val out = ArrayList<Piece>()
        for (l in lines) when {
            l.startsWith("#EXTINF:") -> seconds = l.substringAfter(':').substringBefore(',').toDoubleOrNull() ?: 0.0
            l.startsWith("#EXT-X-BYTERANGE:") -> range(l.substringAfter(':'))
            l.startsWith("#EXT-X-KEY:") -> { val m = marks(l); key = when {
                m["METHOD"] == "NONE" -> null
                // Films and series under copy protection; their keys are not ours to have.
                m["METHOD"] != "AES-128" || (m["KEYFORMAT"] ?: "identity") != "identity" -> throw No("This video is copy-protected and can’t be saved")
                else -> Key(at(base, m["URI"] ?: throw No("This video can’t be saved")), m["IV"]?.removePrefix("0x")?.removePrefix("0X")?.padStart(32, '0')?.chunked(2)?.map { it.toInt(16).toByte() }?.toByteArray())
            } }
            l.startsWith("#EXT-X-MAP:") -> { val m = marks(l); val r = m["BYTERANGE"]
                head = Piece(at(base, m["URI"] ?: throw No("This video can’t be saved")), r?.substringAfter('@', "0")?.toLongOrNull() ?: 0, r?.substringBefore('@')?.toLongOrNull() ?: -1, key, number, 0.0) }
            l.isEmpty() || l.startsWith("#") -> Unit
            else -> {
                val url = at(base, l)
                out += Piece(url, from.coerceAtLeast(0), size, key, number++, seconds, head)
                next = if (size >= 0) from.coerceAtLeast(0) + size else 0
                from = -1; size = -1; seconds = 0.0
            }
        }
        if (out.isEmpty()) throw No("This video can’t be saved")
        return Reel(out)
    }

    fun open(b: ByteArray, key: ByteArray, piece: Piece): ByteArray {
        val iv = piece.key!!.iv ?: ByteBuffer.allocate(16).putLong(0).putLong(piece.number).array()
        return javax.crypto.Cipher.getInstance("AES/CBC/PKCS5Padding").run { init(javax.crypto.Cipher.DECRYPT_MODE, javax.crypto.spec.SecretKeySpec(key, "AES"), javax.crypto.spec.IvParameterSpec(iv)); doFinal(b) }
    }

    /** Some sites put a small picture before each piece of a transport stream, so that it looks like one. Where the stream itself begins. */
    fun begins(b: ByteArray): Int {
        fun at(i: Int) = (0..4).all { i + it * 188 >= b.size || b[i + it * 188] == 0x47.toByte() }
        if (b.size < 188 * 5 || at(0) || b[0] != 0x89.toByte() && b[0] != 0xFF.toByte() && b[0] != 'G'.code.toByte() && b[0] != 'B'.code.toByte() && b[0] != 'R'.code.toByte()) return 0
        return (1..minOf(b.size - 188 * 5, 1 shl 20)).firstOrNull(::at) ?: 0
    }

    /** Sound out of a transport stream comes several frames at a time, each with a header that an MP4 has no place for. Null: it is not like that. */
    fun adts(b: ByteBuffer, size: Int): List<IntRange>? {
        val at = { i: Int -> b.get(i).toInt() and 0xFF }
        val list = ArrayList<IntRange>(); var i = 0
        while (i + 7 <= size) {
            if (at(i) != 0xFF || at(i + 1) and 0xF6 != 0xF0) return null
            val head = if (at(i + 1) and 1 == 1) 7 else 9
            val long = (at(i + 3) and 3 shl 11) or (at(i + 4) shl 3) or (at(i + 5) shr 5)
            if (long <= head || i + long > size) break
            list += i + head until i + long; i += long
        }
        return list.ifEmpty { null }
    }

    /** Picture and sound from one or two files of pieces into one MP4, without making anything anew: nothing of the quality is lost. */
    fun join(from: List<File>, to: java.io.FileDescriptor, go: () -> Boolean) {
        if (from.all(Fragments::isOne)) { java.io.FileOutputStream(to).channel.let { Fragments.join(from, it, go) }; return }
        val mux = MediaMuxer(to, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
        val open = ArrayList<MediaExtractor>()
        try {
            class Way(val x: MediaExtractor, val out: Int, val gap: Long, val sound: Boolean) { var add = 0L; var last = Long.MIN_VALUE }
            val ways = ArrayList<Pair<MediaExtractor, Map<Int, Way>>>()
            var most = 1 shl 20
            val had = HashSet<String>()
            for (f in from) {
                val x = MediaExtractor().also { open += it; it.setDataSource(f.path) }
                val m = HashMap<Int, Way>()
                for (i in 0 until x.trackCount) {
                    val t = x.getTrackFormat(i); val kind = (t.getString(MediaFormat.KEY_MIME) ?: "").substringBefore('/')
                    if (kind !in setOf("video", "audio") || !had.add(kind)) continue
                    if (t.containsKey(MediaFormat.KEY_MAX_INPUT_SIZE)) most = maxOf(most, t.getInteger(MediaFormat.KEY_MAX_INPUT_SIZE))
                    m[i] = Way(x, mux.addTrack(t), if (kind == "video") 33_000 else 1_024_000_000L / (if (t.containsKey(MediaFormat.KEY_SAMPLE_RATE)) t.getInteger(MediaFormat.KEY_SAMPLE_RATE) else 48_000).coerceAtLeast(8_000), kind == "audio"); x.selectTrack(i)
                }
                ways += x to m
            }
            if (had.isEmpty()) throw No("This video can’t be saved")
            mux.start()
            var room = ByteBuffer.allocate(maxOf(most, 4 shl 20))
            val info = MediaCodec.BufferInfo()
            // The file whose next piece is the earliest goes first, so that picture and sound lie beside each other.
            while (true) {
                if (!go()) throw java.io.InterruptedIOException("stopped")
                val (x, m) = ways.filter { it.first.sampleTrackIndex >= 0 }.minByOrNull { it.first.sampleTime } ?: break
                val w = m.getValue(x.sampleTrackIndex)
                val n = x.sampleSize.toInt()
                if (n > room.capacity()) room = ByteBuffer.allocate(n + (1 shl 20))
                room.clear()
                val got = x.readSampleData(room, 0)
                // Where an insertion begins or ends, a site's clock can jump, or begin again.
                var time = x.sampleTime + w.add
                if (w.last != Long.MIN_VALUE && (time - w.last > 10_000_000 || w.last - time > 1_000_000)) { w.add += w.last + w.gap - time; time = w.last + w.gap }
                // Android's reader gives two pieces of sound the same time now and then. Pictures may well come out of order.
                if (w.sound && w.last != Long.MIN_VALUE && time <= w.last) time = w.last + w.gap / 2
                w.last = time
                val key = if (x.sampleFlags and MediaExtractor.SAMPLE_FLAG_SYNC != 0) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0
                val frames = if (w.sound) adts(room, got) else null
                if (frames == null) { info.set(0, got, time.coerceAtLeast(0), key); mux.writeSampleData(w.out, room, info) }
                else for ((k, f) in frames.withIndex()) { w.last = time + k * w.gap; info.set(f.first, f.last - f.first + 1, w.last.coerceAtLeast(0), key); mux.writeSampleData(w.out, room, info) }
                x.advance()
            }
            mux.stop()
        } finally { open.forEach { it.release() }; runCatching { mux.release() } }
    }
}
