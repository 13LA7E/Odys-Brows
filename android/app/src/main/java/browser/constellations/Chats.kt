package browser.constellations

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors

/** What goes along with a question, or comes with an answer. `kind`: page, file, image, audio, video. `file`: its name beside the chat. */
class Piece(val kind: String, val name: String, val text: String = "", val file: String = "", var bytes: ByteArray? = null, var seen: Boolean = true) {
    val media get() = kind == "image" || kind == "audio" || kind == "video"
    /** About how many tokens; for what isn't words, roughly. */
    val tokens get() = when (kind) { "image" -> 800L; "audio", "video" -> 4000L; else -> Ai.tokens(text) }
}
/** One message, yours or the assistant's. */
class Said(val role: String, var text: String, val pieces: List<Piece> = emptyList(), val sources: List<Ai.Source> = emptyList(), val tools: List<String> = emptyList())
class Chat(val id: String, var title: String, var changed: Long, var pinned: Boolean, val words: List<Said>)

/** Conversations, each a file of its own, what was attached beside it. Those of private tabs never come here, and nothing of them is ever sent anywhere. */
class Chats(private val dir: File) {
    /** For the main thread; filled by `load`. */
    val all = LinkedHashMap<String, Chat>()
    var loaded = false; private set
    private val work = Executors.newSingleThreadExecutor()

    fun load(then: () -> Unit) {
        if (loaded) return then()
        work.execute { val l = read(); Net.main { if (!loaded) { l.forEach { all.putIfAbsent(it.id, it) }; loaded = true }; then() } }
    }
    private fun read(): List<Chat> {
        val files = dir.listFiles() ?: return emptyList()
        val chats = files.filter { it.extension == "json" }.mapNotNull { f -> runCatching { chat(JSONObject(f.readText())).takeIf { it.id == f.nameWithoutExtension } }.getOrNull() }
        files.filter { it.extension == "part" }.forEach { it.delete() }
        // With one that can't be read nobody knows what belongs to it.
        if (chats.size == files.count { it.extension == "json" }) { val used = chats.flatMap(::files).toSet(); files.filter { MEDIA.matches(it.name) && it.name !in used && System.currentTimeMillis() - it.lastModified() > 86_400_000 }.forEach { it.delete() } }
        return chats.sortedByDescending { it.changed }
    }
    private fun files(c: Chat) = c.words.flatMap { w -> w.pieces.map { it.file } }.filter { it.isNotEmpty() }

    fun save(c: Chat) {
        all[c.id] = c
        val words = json(c).toString()
        // New media is written first: a chat must not name a file that isn't there.
        val fresh = c.words.flatMap { it.pieces }.filter { it.file.isNotEmpty() && it.bytes != null }.map { it.file to it.bytes!! }
        work.execute { for ((n, b) in fresh) if (MEDIA.matches(n) && !File(dir, n).exists()) keepFile(dir, n) { it.write(b) }; keepFile(dir, "${c.id}.json") { it.write(words.toByteArray()) } }
        // Without the list nobody knows which is the oldest.
        if (loaded) all.values.filter { !it.pinned }.sortedByDescending { it.changed }.drop(MOST).let { if (it.isNotEmpty()) delete(it) }
    }
    fun delete(some: List<Chat>) {
        some.forEach { all.remove(it.id) }
        // A branch shows the same pictures.
        val used = all.values.flatMap(::files).toSet(); val gone = if (loaded) some.flatMap(::files).filter { it !in used && MEDIA.matches(it) } else emptyList()
        val ids = some.map { it.id }
        work.execute { (ids.map { "$it.json" } + gone).forEach { File(dir, it).delete() } }
    }
    fun file(name: String) = File(dir, name).takeIf { MEDIA.matches(name) }
    /** Not for the main thread where it isn't in memory. */
    fun bytes(p: Piece): ByteArray? = p.bytes ?: file(p.file)?.let { f -> runCatching { f.readBytes() }.getOrNull() }

    companion object {
        const val MOST = 100
        private val MEDIA = Regex("[0-9a-f]{16}\\.(jpg|png|webp|mp3|wav|mp4)")
        @Volatile private var one: Chats? = null
        fun of(c: android.content.Context) = one ?: Chats(File(c.filesDir, "chats")).also { one = it }

        fun title(words: String) = words.split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ").take(60).ifEmpty { "Conversation" }

        private fun json(c: Chat) = JSONObject().put("id", c.id).put("title", c.title).put("changed", c.changed).put("pinned", c.pinned).put("words", JSONArray(c.words.map { w ->
            JSONObject().put("role", w.role).put("text", w.text).put("tools", JSONArray(w.tools)).put("sources", JSONArray(w.sources.map { JSONObject().put("title", it.title).put("url", it.url) }))
                .put("pieces", JSONArray(w.pieces.map { JSONObject().put("kind", it.kind).put("name", it.name).put("text", it.text).put("file", it.file).put("seen", it.seen) })) }))
        private fun chat(o: JSONObject): Chat {
            fun JSONObject.list(n: String) = getJSONArray(n).let { l -> (0 until l.length()).map { l.getJSONObject(it) } }
            return Chat(o.getString("id"), o.getString("title"), o.getLong("changed"), o.optBoolean("pinned"), o.list("words").map { w ->
                Said(w.getString("role"), w.getString("text"), w.list("pieces").map { Piece(it.getString("kind"), it.getString("name"), it.optString("text"), it.optString("file"), null, it.optBoolean("seen", true)) },
                    w.list("sources").map { Ai.Source(it.optString("title"), it.optString("url")) }.filter { Address.isWeb(it.url) }, w.getJSONArray("tools").let { t -> (0 until t.length()).map { t.getString(it) } }) })
        }

        /** As on the computer. */
        fun markdown(title: String, words: List<Said>) = buildString {
            append("# $title\n\n")
            for (w in words) {
                append(if (w.role == "user") "**You**\n\n" else "**Assistant**\n\n").append(w.text.trim()).append("\n\n")
                if (w.pieces.isNotEmpty()) append("_(attached: ${w.pieces.joinToString(", ") { it.name }})_\n\n")
                if (w.tools.isNotEmpty()) append("_(used: ${w.tools.joinToString(", ")})_\n\n")
                w.sources.forEachIndexed { i, s -> append("${i + 1}. [${s.title.replace("[", "").replace("]", "")}](${s.url})\n") }
                if (w.sources.isNotEmpty()) append("\n")
            }
        }
    }
}

/** The conversations that were kept. */
fun MainActivity.chatsPage(open: (Chat) -> Unit): Unit = sheets.open("Conversations") {
    val all = Chats.of(context); var typed = ""
    lateinit var list: Sheet
    fun fill() {
        list.removeAllViews()
        val w = typed.trim().lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
        val shown = all.all.values.filter { c -> w.isEmpty() || (c.title + "\n" + c.words.joinToString("\n") { it.text }).lowercase().let { t -> w.all { it in t } } }.sortedWith(compareByDescending<Chat> { it.pinned }.thenByDescending { it.changed })
        shown.forEachIndexed { i, c ->
            val last = c.words.lastOrNull { it.role != "user" }?.text?.let { Mcp.plain(it.replace("**", ""), 120) } ?: ""
            val r = list.row(c.title, listOf(whenWas(c.changed), last).filter { it.isNotEmpty() }.joinToString("  "), act = { open(c) }, hold = { chatCard(c) })
            r.setPadding(dp(60), dp(16), dp(24), dp(12)); r.gravity = android.view.Gravity.TOP
            ((r.getChildAt(0) as android.widget.LinearLayout).getChildAt(1) as? android.widget.TextView)?.apply { maxLines = 2; ellipsize = android.text.TextUtils.TruncateAt.END }
            r.background = press(Bead(r, c.pinned, i == 0, i == shown.size - 1), 0f)
            if (c.pinned) r.contentDescription = "Pinned, ${r.contentDescription}"
        }
        if (shown.isEmpty()) list.words(if (!all.loaded) "" else if (w.isNotEmpty()) "Nothing found." else "What you ask is kept here, on this phone only. Questions in private tabs are not.")
    }
    field("", "Search conversations", "") { typed = it; fill() }
    list = part()
    if (all.loaded && all.all.isNotEmpty()) button("Delete all") { cards.question("Delete all conversations?", "They can’t be brought back.", buttons = listOf("Cancel" to {}, "Delete" to { Talk.plain.clear(); all.delete(all.all.values.toList()); sheets.refresh() })) }
    if (all.loaded) fill() else all.load { if (sheets.top == "Conversations") sheets.refresh() }
}

private fun MainActivity.chatCard(c: Chat) {
    val all = Chats.of(this); val col = cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
    fun item(icon: String, name: String, act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name) { cards.close(true); act() })
    fun again() { if (sheets.top == "Conversations") sheets.refresh() }
    item(Look.PIN, if (c.pinned) "Unpin" else "Pin to the top") { c.pinned = !c.pinned; all.save(c); again() }
    item(Look.PEN, "Rename") { val f = cards.field("Name", c.title); cards.question("Rename", "", listOf(f), listOf("Cancel" to {}, "Rename" to { f.text.toString().trim().take(80).let { if (it.isNotEmpty()) { c.title = it; if (Talk.plain.id == c.id) Talk.plain.title = it; all.save(c); again() } } })) }
    item(Look.SAVE, "Save as a file") { export(c.title, c.words) }
    item(Look.TRASH, "Delete") { cards.question("Delete “${c.title}”?", "It can’t be brought back.", buttons = listOf("Cancel" to {}, "Delete" to { if (Talk.plain.id == c.id) Talk.plain.clear(); all.delete(listOf(c)); again() })) }
    cards.open(col)
}

fun MainActivity.export(title: String, words: List<Said>) { val text = Chats.markdown(title, words); saveAs("${Notes.fileName(title)}.md", "text/markdown") { it.write(text.toByteArray()) } }
