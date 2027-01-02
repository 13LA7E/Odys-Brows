package browser.constellations

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.OutputStream
import java.security.SecureRandom
import java.util.concurrent.Executors
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/**
 * Notes (H8), kept as on the computer (`app/shell/src/notes.rs`): each one a file of its own, its text Markdown, its
 * pictures beside it and named in the text as `![words](note:<name>)`. Nothing here is ever sent anywhere.
 */
class Note(val id: String, var text: String = "", var folder: String = "", var pinned: Boolean = false, var made: Long = 0, var changed: Long = 0, var trashed: Long = 0)

/** Writes a file whole or not at all. */
fun keepFile(dir: File, name: String, fill: (OutputStream) -> Unit) = runCatching {
    dir.mkdirs()
    val part = File(dir, "$name.part")
    part.outputStream().use { fill(it); it.fd.sync() }
    check(part.renameTo(File(dir, name)))
}.isSuccess

private const val SIDE = 1600
/** A picture, no larger than a screen needs. Throws when it is none. */
fun smallPicture(bytes: ByteArray): android.graphics.Bitmap = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(java.nio.ByteBuffer.wrap(bytes))) { d, info, _ ->
    d.allocator = android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE
    val long = maxOf(info.size.width, info.size.height)
    if (long > SIDE) d.setTargetSize((info.size.width * SIDE / long).coerceAtLeast(1), (info.size.height * SIDE / long).coerceAtLeast(1))
}

class Notes(private val dir: File) {
    /** What is known of them, for the main thread. Filled by `load`. */
    val all = LinkedHashMap<String, Note>()
    var loaded = false; private set
    private val work = Executors.newSingleThreadExecutor()

    fun load(then: () -> Unit) {
        if (loaded) return then()
        work.execute { val l = read(); Net.main { if (!loaded) { l.forEach { all.putIfAbsent(it.id, it) }; loaded = true }; then() } }
    }
    private fun read(): List<Note> {
        val files = dir.listFiles() ?: return emptyList()
        val notes = files.filter { it.extension == "json" }.mapNotNull { f -> runCatching {
            val o = JSONObject(f.readText())
            Note(o.getString("id"), o.getString("text"), o.optString("folder"), o.optBoolean("pinned"), o.optLong("made"), o.optLong("changed"), o.optLong("trashed")).takeIf { it.id == f.nameWithoutExtension && ID.matches(it.id) }
        }.getOrNull() }
        val now = System.currentTimeMillis()
        val (old, good) = notes.partition { it.trashed > 0 && now - it.trashed > TRASH_DAYS * DAY }
        old.forEach { File(dir, "${it.id}.json").delete() }
        files.filter { it.extension == "part" }.forEach { it.delete() }
        // With one that can't be read nobody knows which pictures it shows.
        if (notes.size == files.count { it.extension == "json" }) {
            val used = good.flatMap { pictures(it.text) }.toSet()
            files.filter { PICTURE.matches(it.name) && it.name !in used && now - it.lastModified() > DAY }.forEach { it.delete() }
        }
        return good.sortedByDescending { it.changed }
    }

    /** Writes it down as it is now; `told` hears whether that went well. */
    fun save(n: Note, told: (Boolean) -> Unit = {}) {
        all[n.id] = n
        if (n.text.length > MOST) return told(false)
        val words = json(n).toString()
        work.execute { val good = write("${n.id}.json") { it.write(words.toByteArray()) }; Net.main { told(good) } }
    }
    private fun json(n: Note) = JSONObject().put("id", n.id).put("text", n.text).put("folder", n.folder).put("pinned", n.pinned).put("made", n.made).put("changed", n.changed).put("trashed", n.trashed)
    private fun write(name: String, fill: (OutputStream) -> Unit) = keepFile(dir, name, fill)
    fun delete(some: List<Note>) { some.forEach { all.remove(it.id) }; val ids = some.map { it.id }; work.execute { ids.forEach { File(dir, "$it.json").delete() } } }

    fun file(picture: String) = File(dir, picture).takeIf { PICTURE.matches(picture) }
    /** Keeps a picture, no larger than a screen needs; `then` gets its name, or null. */
    fun add(from: () -> java.io.InputStream?, then: (String?) -> Unit) = work.execute {
        val name = runCatching {
            val img = smallPicture(from()!!.use { it.readNBytesUpTo(40_000_000) })
            val (end, kind) = if (img.hasAlpha()) "png" to android.graphics.Bitmap.CompressFormat.PNG else "jpg" to android.graphics.Bitmap.CompressFormat.JPEG
            "${newId()}.$end".also { n -> check(write(n) { o -> check(img.compress(kind, 88, o)) }) }
        }.getOrNull()
        Net.main { then(name) }
    }

    /**
     * For the backup, in the computer's form: every note that is not in the trash, and its pictures as far as there is
     * `room` (bytes of base64). Ask for the notes on the main thread and call the rest away from it. Returns how many pictures were left out.
     */
    fun pack(some: List<Note>, to: JSONObject, room: Int): Int {
        var free = room; var left = 0; val pics = JSONObject()
        for (p in some.flatMap { pictures(it.text) }.distinct()) {
            val f = file(p)?.takeIf { it.isFile && it.length() < free / 4 * 3 }
            val data = f?.let { runCatching { java.util.Base64.getEncoder().encodeToString(it.readBytes()) }.getOrNull() }
            if (data == null || data.length > free) left++ else { free -= data.length; pics.put(p, data) }
        }
        to.put("notes", JSONArray(some.map(::json))).put("notePictures", pics)
        return left
    }
    /** From a backup: adds the notes that are not here yet, with their pictures; what is here stays as it is. Call when loaded. */
    fun unpack(from: JSONObject): Int {
        val l = from.optJSONArray("notes") ?: return 0; val pics = from.optJSONObject("notePictures"); var added = 0
        for (i in 0 until l.length()) {
            val o = l.optJSONObject(i) ?: continue; val id = o.optString("id"); val text = o.optString("text")
            if (!ID.matches(id) || id in all || text.length > MOST) continue
            // The pictures first: a note must not show one that isn't there.
            for (p in pictures(text)) pics?.optString(p)?.takeIf { it.isNotEmpty() }?.let { data -> work.execute {
                if (!File(dir, p).exists()) runCatching { java.util.Base64.getDecoder().decode(data) }.getOrNull()?.let { b -> write(p) { it.write(b) } }
            } }
            save(Note(id, text, o.optString("folder").take(40), o.optBoolean("pinned"), o.optLong("made"), o.optLong("changed"))); added++
        }
        return added
    }

    /** All of them as Markdown in one archive, in their folders, the pictures beside them. */
    fun export(some: List<Note>, to: OutputStream) = ZipOutputStream(to).use { z ->
        val taken = HashSet<String>()
        fun put(path: String, fill: () -> Unit) { z.putNextEntry(ZipEntry(path)); fill(); z.closeEntry() }
        for (n in some) {
            val under = if (n.folder.isEmpty()) "" else fileName(n.folder) + "/"
            for (p in pictures(n.text).distinct()) file(p)?.takeIf { it.isFile && taken.add(under + p) }?.let { f -> put(under + p) { f.inputStream().use { it.copyTo(z) } } }
            val name = fileName(title(n.text)); var path = "$under$name.md"; var i = 2
            while (!taken.add(path.lowercase())) path = "$under$name (${i++}).md"
            put(path) { z.write(n.text.replace("](note:", "](").toByteArray()) }
        }
    }

    companion object {
        const val TRASH_DAYS = 30
        const val MOST = 400_000
        private const val DAY = 86_400_000L
        private val ID = Regex("[0-9a-f]{16}")
        val PICTURE = Regex("[0-9a-f]{16}\\.(png|jpg|webp)")
        private val SHOWN = Regex("]\\(note:([0-9a-f]{16}\\.(?:png|jpg|webp))\\)")
        @Volatile private var one: Notes? = null
        fun of(c: android.content.Context) = one ?: Notes(File(c.filesDir, "notes")).also { one = it }

        fun newId() = ByteArray(8).also { SecureRandom().nextBytes(it) }.joinToString("") { "%02x".format(it) }
        fun pictures(text: String) = SHOWN.findAll(text).map { it.groupValues[1] }.toList()

        /** A line without its Markdown. */
        fun plain(line: String) = line.replace(Regex("^\\s*(#{1,6} |> |[-*+] (\\[[ xX]] )?|\\d{1,4}[.)] |```.*)"), "").replace(Regex("!\\[([^]]*)]\\(note:[^)]*\\)"), "").replace(Regex("\\[([^]]*)]\\([^)]*\\)"), "$1").replace(Regex("\\*\\*|~~|`"), "").trim()
        /** The first line with words in it. */
        fun title(text: String) = text.lineSequence().map(::plain).firstOrNull { it.isNotEmpty() }?.take(80) ?: if ("](note:" in text) "Picture" else "Note"
        fun rest(text: String) = text.lineSequence().map(::plain).filter { it.isNotEmpty() }.drop(1).take(3).joinToString(" ").take(160)
        fun fileName(s: String) = s.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), " ").replace(Regex("\\s+"), " ").trim(' ', '.').take(80).ifEmpty { "Note" }

        /** What is written down for a page, or for words chosen on it, with its link. */
        fun fromPage(words: String, page: String, url: String): String {
            val site = url.substringAfter("://").substringBefore('/')
            fun label(t: String) = t.replace('[', ' ').replace(']', ' ').split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")
            val name = page.split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ").ifEmpty { site }
            val link = url.replace(" ", "%20").replace("(", "%28").replace(")", "%29")
            return if (words.isBlank()) "# $name\n\n[${label(site)}]($link)\n" else words.trim().lines().joinToString("") { "> ${it.trim()}\n" } + "\n[${label(name)}]($link)\n"
        }
    }
}
