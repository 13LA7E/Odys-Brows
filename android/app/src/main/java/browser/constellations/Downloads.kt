package browser.constellations

import android.annotation.SuppressLint
import android.content.ContentValues
import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.util.AtomicFile
import android.webkit.MimeTypeMap
import org.json.JSONArray
import org.json.JSONObject
import org.mozilla.geckoview.GeckoWebExecutor
import org.mozilla.geckoview.WebRequest
import org.mozilla.geckoview.WebResponse
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.nio.ByteBuffer
import java.util.concurrent.Executors

/** Saves files into Android's Downloads folder: over several connections, with pauses, and looked at when they are done. */
class Downloads(c: Context) {
    enum class State { WAITING, RUNNING, PAUSED, FAILED, DONE }
    /** A piece of the file, from its first byte to the one after its last; `at`: the next one to fetch. */
    class Part(val from: Long, @Volatile var to: Long, @Volatile var at: Long = from)

    class Job(val id: Int, var url: String, var name: String, var size: Long, var type: String, val page: String = "", val private: Boolean = false, val time: Long = System.currentTimeMillis()) {
        @Volatile var state = State.WAITING
        /** What the server calls this version of the file; without it a stopped download starts over. */
        var mark = ""
        var ranges = false
        var parts = emptyList<Part>()
        var file: Uri? = null
        var hash = ""
        /** What the look at the finished file found, and whether it is bad. */
        var verdict = ""
        var harmful = false
        var why = ""
        /** How long a film or a sound is, and how far the owner was in it; in milliseconds. */
        @Volatile var length = 0L
        var seen = 0L
        /** Which start of this job is running; an older one stops when it sees another number. */
        @Volatile var run = 0
        @Volatile var speed = 0L
        /** One that comes in pieces: where the list of its pieces is, and that of its sound when it has its own. */
        var reel = ""
        var sound = ""
        val done get() = parts.sumOf { it.at - it.from }
        /** In the private folder: a file of the app's own, which no other app can open. */
        @Volatile var locked = false
        val running get() = state == State.RUNNING || state == State.WAITING
        val failed get() = state == State.FAILED
    }

    val jobs = ArrayList<Job>()
    /** Told on the main thread when something about a job changes. */
    var watcher: (Job) -> Unit = {}
    /** The app's window, for its pill: whatever else is watching. */
    var also: () -> Unit = {}
    private val app = c.applicationContext
    private val files = app.contentResolver
    private val work = Executors.newCachedThreadPool()
    private val main = Handler(Looper.getMainLooper())
    private val book = AtomicFile(File(app.filesDir, "downloads.json"))
    private val web by lazy { GeckoWebExecutor(Engine.runtime) }
    private var next = 1
    private val safe get() = File(app.filesDir, "safe").apply { mkdirs() }

    init {
        runCatching { JSONObject(String(book.readFully())) }.getOrNull()?.optJSONArray("jobs")?.let { l -> for (i in 0 until l.length()) l.optJSONObject(i)?.let { o ->
            jobs += Job(o.optInt("id"), o.optString("url"), o.optString("name"), o.optLong("size", -1), o.optString("type"), o.optString("page"), false, o.optLong("time")).apply {
                state = runCatching { State.valueOf(o.optString("state")) }.getOrDefault(State.FAILED).let { if (it == State.RUNNING || it == State.WAITING) State.PAUSED else it }
                mark = o.optString("mark"); ranges = o.optBoolean("ranges"); hash = o.optString("hash"); verdict = o.optString("verdict"); harmful = o.optBoolean("harmful"); why = o.optString("why"); length = o.optLong("length"); seen = o.optLong("seen"); locked = o.optBoolean("locked"); reel = o.optString("reel"); sound = o.optString("sound")
                file = o.optString("file").ifEmpty { null }?.let(Uri::parse)
                parts = o.optJSONArray("parts")?.let { p -> (0 until p.length()).mapNotNull { p.optJSONArray(it) }.map { Part(it.getLong(0), it.getLong(1), it.getLong(2)) } } ?: emptyList()
            }
        } }
        // A file in the private folder that the list no longer knows is not lost.
        val known = jobs.mapNotNull { it.file?.takeIf { f -> f.scheme == "file" }?.lastPathSegment }.toSet()
        for (f in safe.listFiles().orEmpty()) if (f.name !in known) { if (f.name.endsWith(PART)) f.delete() else jobs += Job((jobs.maxOfOrNull { it.id } ?: 0) + 1, "", f.name.substringAfter('-'), f.length(), typeOf(f.name), "", false, f.lastModified()).apply { state = State.DONE; locked = true; file = Uri.fromFile(f); parts = listOf(Part(0, size, size)) } }
        next = (jobs.maxOfOrNull { it.id } ?: 0) + 1
        mend()
    }

    /** Films that an older version saved as "get.php" get the name of what they are; before that they could not be played. */
    private fun mend() {
        val odd = jobs.filter { it.state == State.DONE && it.file != null && it.type == "application/octet-stream" }
        if (odd.isNotEmpty()) work.execute { for (j in odd) runCatching {
            val start = files.openInputStream(j.file!!)!!.use { it.readNBytesUpTo(4096) }
            val name = Files.better(j.name, start) ?: return@runCatching
            val (file, now) = rename(j.file!!, name) ?: return@runCatching
            main.post { j.file = file; j.name = now; j.type = typeOf(now); save(); watcher(j) }
        } }
    }
    private fun rename(f: Uri, name: String): Pair<Uri, String>? {
        if (f.scheme == "file") { val old = File(f.path!!); val new = File(old.parentFile, "${old.name.substringBefore('-')}-${name.replace('/', '_').takeLast(120)}"); return if (!new.exists() && old.renameTo(new)) Uri.fromFile(new) to name else null }
        if (runCatching { files.update(f, ContentValues().apply { put(MediaStore.MediaColumns.DISPLAY_NAME, name); put(MediaStore.MediaColumns.MIME_TYPE, typeOf(name)) }, null, null) }.getOrDefault(0) == 0) return null
        return f to (files.query(f, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null } ?: name)
    }

    private fun text(): String {
        var room = 300 // the private folder is never cut short
        return JSONObject().put("jobs", JSONArray(jobs.filter { it.locked || !it.private && room-- > 0 }.map { j -> JSONObject().put("id", j.id).put("url", j.url).put("name", j.name).put("size", j.size).put("type", j.type).put("page", j.page).put("time", j.time).put("state", j.state.name)
            .put("mark", j.mark).put("ranges", j.ranges).put("hash", j.hash).put("verdict", j.verdict).put("harmful", j.harmful).put("why", j.why).put("length", j.length).put("seen", j.seen).put("locked", j.locked).put("reel", j.reel).put("sound", j.sound).put("file", j.file?.toString() ?: "").put("parts", JSONArray(j.parts.map { JSONArray(listOf(it.from, it.to, it.at)) })) })).toString()
    }
    private fun write(t: String) = synchronized(book) { val s = book.startWrite(); try { s.write(t.toByteArray()); book.finishWrite(s) } catch (e: IOException) { book.failWrite(s); throw e } }
    fun save() { val t = text(); work.execute { runCatching { write(t) } } }

    private fun WebResponse.head(n: String) = headers.entries.find { it.key.equals(n, true) }?.value

    /** What a server's answer is about, as a job that has not begun. */
    /** `end`: an ending our own pages add to a name and that does not belong to it. */
    fun describe(r: WebResponse, page: String, private: Boolean, end: String = "", called: String = ""): Job {
        val told = r.head("content-type")?.substringBefore(';')?.trim()?.lowercase()
        val types = MimeTypeMap.getSingleton()
        val name = Address.fileName(r.head("content-disposition"), r.uri, told, types::getExtensionFromMimeType).removeSuffix(end).let { n ->
            // A film is called what its page is called, unless the site names the file itself.
            // (The engine itself puts the address's last part there when the page starts the download.)
            val named = r.head("content-disposition")?.contains("filename", true) == true && n.substringBeforeLast('.') != Address.fileName(null, r.uri, told, types::getExtensionFromMimeType).substringBeforeLast('.')
            if (called.isBlank() || named) n else titled(called) + "." + n.substringAfterLast('.', "mp4").let { if (it.lowercase() in Address.SCRIPTS || it == "bin") "mp4" else it }
        }
        return Job(next++, r.uri, name, -1, typeOf(name), page, private).also { learn(it, r) }
    }
    private fun titled(s: String) = s.filter { it >= ' ' && it !in "\u007f<>:\"|?*/\\" && Character.getType(it) != Character.FORMAT.toInt() }.trim().trim('.').take(90).trim().ifEmpty { "Video" }
    /** The ending decides what Android does with the file, so the type has to agree with it. */
    private fun typeOf(name: String) = MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream"

    private fun learn(j: Job, r: WebResponse) {
        // A packed answer has another length than the file.
        val packed = r.head("content-encoding")?.let { it != "identity" } == true
        j.size = if (packed) -1 else r.head("content-length")?.toLongOrNull() ?: -1
        j.mark = r.head("etag")?.takeIf { !it.startsWith("W/") } ?: r.head("last-modified") ?: ""
        j.ranges = !packed && j.size > 0 && r.head("accept-ranges").equals("bytes", true) && j.mark.isNotEmpty() && Address.isWeb(j.url)
    }

    // --- Starting and stopping ---

    /** `once`: only the page itself gets this answer, so it can't be fetched in parts or gone on with. */
    fun start(r: WebResponse, j: Job, once: Boolean = false) { if (once) j.ranges = false; begin(r, j) }
    private fun begin(r: WebResponse, j: Job) { jobs.add(0, j); if (full() && Address.isWeb(j.url)) { runCatching { r.body?.close() }; report(j) } else run(j, r) }
    /** A film in pieces, made into one file. */
    fun start(q: Stream.Quality, title: String, page: String, private: Boolean, locked: Boolean) {
        val j = Job(next++, q.url, titled(title) + ".mp4", -1, "video/mp4", page, private).apply { reel = q.url; sound = q.sound; this.locked = locked }
        jobs.add(0, j)
        if (full()) { j.state = State.WAITING; report(j) } else run(j, null)
    }
    /** What a list of pieces offers. `then` gets nothing when it is none. */
    fun qualities(urls: List<String>, page: String, private: Boolean, long: Double, then: (List<Stream.Quality>, String) -> Unit) = work.execute {
        val who = Job(0, "", "", 0, "", page, private)
        val why = java.util.concurrent.ConcurrentLinkedQueue<String>()
        class Found(val sizes: List<Stream.Quality>, val all: Boolean, val seconds: Double)
        fun look(u: String): Found? {
            val (t, at) = runCatching { words(u, who) }.getOrNull()?.takeIf { Stream.isList(it.first) } ?: return null
            val sizes = runCatching { Stream.choices(t, at) }.getOrNull() ?: emptyList()
            if (sizes.isEmpty()) return runCatching { Stream.reel(t, at) }.onFailure { why += it.message ?: "" }.getOrNull()?.let { Found(listOf(Stream.Quality("As it plays", at, "", 0, 0)), false, it.seconds) }
            // How long it is stands in the lists it names. Only asked for when there is a choice to be made.
            return Found(sizes, true, if (urls.size < 2 || long <= 0) 0.0 else runCatching { words(sizes.last().url, who).let { (a, b) -> Stream.reel(a, b).seconds } }.getOrDefault(0.0))
        }
        val asked = urls.take(6).map { u -> java.util.concurrent.FutureTask { look(u) }.also { Thread(it, "lists").start() } }
        val lists = asked.mapNotNull { runCatching { it.get() }.getOrNull() }
        // The list of all sizes says the most; without one, what the page plays now.
        val found = Stream.fitting(lists.sortedByDescending { it.all }.map { it to it.seconds }, long)
        main.post { then(found?.sizes ?: emptyList(), why.firstOrNull { it.isNotEmpty() } ?: "") }
    }
    private fun words(url: String, j: Job): Pair<String, String> { val r = piece(url, j); if (r.statusCode !in 200..299) throw Told("The site answered ${r.statusCode}"); return String((r.body ?: throw IOException("nothing in the answer")).use { it.readNBytesUpTo(8_000_000) }) to r.uri }

    private fun full() = Prefs.atOnce > 0 && jobs.count { it.state == State.RUNNING } >= Prefs.atOnce || Prefs.wifiOnly && metered()
    private fun metered() = app.getSystemService(ConnectivityManager::class.java).let { m -> m.getNetworkCapabilities(m.activeNetwork)?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) != true }
    /** Lets those begin that wait for their turn or for Wi-Fi. */
    fun turn() { for (j in jobs.reversed()) if (j.state == State.WAITING && !full()) run(j, null) }

    fun pause(j: Job) { if (j.running) { j.run++; j.state = State.PAUSED; report(j); turn() } }
    fun resume(j: Job) { if (!j.running && j.state != State.DONE) { j.why = ""; if (full()) { j.state = State.WAITING; report(j) } else run(j, null) } }
    /** Out of the list; what is not whole is deleted with it, and the file too when asked. */
    fun drop(j: Job, withFile: Boolean) { j.run++; if (withFile || j.locked || j.state != State.DONE) j.file?.let { f -> work.execute { remove(f) } }; jobs.remove(j); save(); also(); turn() }

    private fun report(j: Job) { save(); Keep.look(app); watcher(j); also() }

    /** What a film's list names. A page on the web gets nothing of this phone or its network that way, also not by being sent on. */
    private fun piece(url: String, j: Job, vararg heads: Pair<String, String>): WebResponse {
        // With a secure DNS of one's own choice, the phone's is asked for nothing.
        val home = if (Prefs.dns == "Automatic" || Prefs.dns == "Off") Address::leadsHome else Address::atHome
        if (home(j.page)) return fetch(url, j, *heads)
        var at = url
        repeat(10) {
            if (home(at)) throw Told("This video can’t be saved")
            val r = fetch(at, j, *heads, more = GeckoWebExecutor.FETCH_FLAGS_NO_REDIRECTS)
            if (r.statusCode !in 300..399) return r
            runCatching { r.body?.close() }
            at = java.net.URL(java.net.URL(at), r.head("location") ?: throw IOException("status ${r.statusCode}")).toString()
            if (!Address.isWeb(at)) throw IOException("not a web address")
        }
        throw IOException("sent on too often")
    }
    @SuppressLint("WrongConstant") // these are bits that go together; the engine only forgot to say so for lint
    private fun fetch(url: String, j: Job?, vararg heads: Pair<String, String>, @GeckoWebExecutor.FetchFlags more: Int = GeckoWebExecutor.FETCH_FLAGS_NONE): WebResponse {
        val q = WebRequest.Builder(url).apply { for ((k, v) in heads) header(k, v); j?.page?.takeIf(Address::isWeb)?.let { referrer(it) } }.build()
        return web.fetch(q, more or if (j?.private == true) GeckoWebExecutor.FETCH_FLAGS_PRIVATE else GeckoWebExecutor.FETCH_FLAGS_NONE).poll(60_000) ?: throw IOException("no answer")
    }
    /** Asks for an address; `then` gets the answer, or null, on the main thread. */
    fun ask(url: String, page: String, private: Boolean, film: Boolean = false, then: (WebResponse?) -> Unit) = work.execute {
        val who = Job(0, url, "", 0, "", page, private)
        var r = runCatching { fetch(url, who) }.getOrNull()
        // Some sites hand a film only to those who ask for a part of it, as players do, and send others a page.
        if (film && (r == null || r.statusCode !in 200..299 || Address.isPage(r.head("content-type")))) runCatching { fetch(url, who, "Range" to "bytes=0-") }.getOrNull()?.let { n ->
            if (n.statusCode == 200 && !Address.isPage(n.head("content-type")) || n.statusCode == 206 && n.head("content-range")?.startsWith("bytes 0-") == true) { runCatching { r?.body?.close() }; r = n } else runCatching { n.body?.close() }
        }
        main.post { then(r?.takeIf { it.statusCode in 200..299 && it.body != null }) }
    }

    private fun run(j: Job, first: WebResponse?) {
        val mine = ++j.run
        j.state = State.RUNNING
        report(j)
        work.execute {
            val failed = runCatching { whole(j, mine, first) }.exceptionOrNull()
            main.post {
                if (j.run != mine) return@post
                if (failed != null) { android.util.Log.i("Constellations", "download: $failed"); j.state = State.FAILED; j.why = (failed as? Told)?.message ?: "The connection broke off"; if (!j.ranges) { j.file?.let { f -> work.execute { remove(f) } }; j.file = null; j.parts = emptyList() } } else j.state = State.DONE
                report(j)
                turn()
            }
        }
    }
    private class Told(words: String) : IOException(words)
    private class Stopped : IOException("stopped")

    private fun folder(j: Job): String {
        if (!Prefs.sortDownloads) return Environment.DIRECTORY_DOWNLOADS
        val kind = Files.group(j.name, j.type)
        return if (kind.isEmpty()) Environment.DIRECTORY_DOWNLOADS else "${Environment.DIRECTORY_DOWNLOADS}/$kind"
    }
    private fun remove(f: Uri) { runCatching { if (f.scheme == "file") File(f.path!!).delete() else files.delete(f, null, null) } }
    /** A new, empty file for this job, where files of its kind belong. */
    private fun place(j: Job, name: String = j.name, type: String = j.type): Uri = if (j.locked) Uri.fromFile(File(safe, "${j.id}-${name.replace('/', '_').takeLast(120)}").also { if (!it.createNewFile()) throw Told("There is no place to save it") }) else place(name, type, folder(j))
    private fun place(name: String, type: String, folder: String) = files.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, ContentValues().apply {
        put(MediaStore.MediaColumns.DISPLAY_NAME, name); put(MediaStore.MediaColumns.MIME_TYPE, type); put(MediaStore.MediaColumns.RELATIVE_PATH, folder); put(MediaStore.MediaColumns.IS_PENDING, 1)
    }) ?: throw Told("There is no place to save it")
    /**
     * Makes the file visible to others and returns the name it got. Android's index can still hold a file of that name that
     * was deleted long ago, and then loses the new one, so it is told to look there again first.
     */
    private fun finish(file: Uri, name: String): String {
        if (file.scheme == "file") return name
        val path = files.query(file, arrayOf(MediaStore.MediaColumns.RELATIVE_PATH), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
        val looked = java.util.concurrent.CountDownLatch(1)
        @Suppress("DEPRECATION") // only for the name of the place, nothing is opened there
        android.media.MediaScannerConnection.scanFile(app, arrayOf("${Environment.getExternalStorageDirectory()}/$path$name"), null) { _, _ -> looked.countDown() }
        looked.await(3, java.util.concurrent.TimeUnit.SECONDS)
        files.update(file, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        return files.query(file, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null } ?: name
    }

    /** Fetches the pieces, a few at once and in their order, and joins them. */
    private fun pieced(j: Job, mine: Int) {
        val room = File(app.cacheDir, "pieces").apply { mkdirs() }
        val kept = ArrayList<File>()
        val some = Executors.newFixedThreadPool(if (Prefs.connections > 0) Prefs.connections else 4)
        try {
            j.file?.let(::remove); j.file = null
            val reels = listOf(j.reel, j.sound).filter { it.isNotEmpty() }.map { u -> words(u, j).let { (t, at) -> Stream.reel(t, at) } }
            val all = Part(0, Long.MAX_VALUE); j.parts = listOf(all); j.size = -1
            val keys = HashMap<String, ByteArray>()
            fun get(p: Stream.Piece): ByteArray {
                var tries = 0
                while (true) try {
                    if (j.run != mine) throw Stopped()
                    val r = if (p.size >= 0) piece(p.url, j, "Range" to "bytes=${p.from}-${p.from + p.size - 1}") else piece(p.url, j)
                    if (r.statusCode !in 200..299) throw IOException("status ${r.statusCode}")
                    r.setReadTimeoutMillis(30_000)
                    var b = r.body!!.use { it.readNBytesUpTo(200_000_000) }
                    if (p.size >= 0 && r.statusCode == 200 && b.size > p.size) b = b.copyOfRange(p.from.toInt(), (p.from + p.size).toInt())
                    return p.key?.let { Stream.open(b, keys.getValue(it.url), p) } ?: b
                } catch (e: IOException) { if (e is Stopped || ++tries > 4) throw e; Thread.sleep(700L * tries) }
            }
            val total = reels.sumOf { it.seconds }.coerceAtLeast(.1); var there = 0.0
            var last = 0L; var then = System.nanoTime()
            for ((i, r) in reels.withIndex()) {
                for (k in (r.pieces + r.pieces.mapNotNull { it.head }).mapNotNull { it.key?.url }.toSet()) keys.getOrPut(k) { piece(k, j).body!!.use { it.readNBytesUpTo(64) }.also { if (it.size != 16) throw Told("This video is copy-protected and can’t be saved") } }
                val f = File(room, "${j.id}-$mine-$i").also { kept += it }
                f.outputStream().buffered(1 shl 18).use { o ->
                    var head: Stream.Piece? = null
                    val ahead = ArrayDeque<java.util.concurrent.Future<ByteArray>>(); val left = r.pieces.iterator(); val order = ArrayDeque<Stream.Piece>()
                    while (true) {
                        while (ahead.size < 6 && left.hasNext()) { val p = left.next(); order += p; ahead += some.submit<ByteArray> { get(p) } }
                        val b = try { (ahead.removeFirstOrNull() ?: break).get() } catch (e: java.util.concurrent.ExecutionException) { throw e.cause ?: e }
                        if (j.run != mine) throw Stopped()
                        val p = order.removeFirst(); if (p.head != null && p.head !== head) { head = p.head; o.write(get(head)) }
                        val skip = Stream.begins(b); o.write(b, skip, b.size - skip); wait(b.size); all.at += b.size; there += p.seconds
                        j.size = (all.at * total / there).toLong().coerceAtLeast(all.at + 1) // a guess that gets better
                        val now = System.nanoTime(); if (now - then > 1_000_000_000) { j.speed = (all.at - last) * 1_000_000_000 / (now - then); last = all.at; then = now }
                    }
                }
            }
            j.file = place(j)
            try { files.openFileDescriptor(j.file!!, "rw")!!.use { Stream.join(kept, it.fileDescriptor) { j.run == mine } } }
            catch (e: IllegalStateException) { android.util.Log.i("Constellations", "join: $e"); throw Told("The pieces of this video don’t fit into one file") }
            catch (e: IllegalArgumentException) { android.util.Log.i("Constellations", "join: $e"); throw Told("The pieces of this video don’t fit into one file") }
            if (j.run != mine) throw Stopped()
            j.size = files.openAssetFileDescriptor(j.file!!, "r")!!.use { it.length }
            j.parts = listOf(Part(0, j.size, j.size))
            j.name = finish(j.file!!, j.name)
            look(j)
        } catch (e: Stream.No) { throw Told(e.message!!) } finally { some.shutdownNow(); kept.forEach { it.delete() } }
    }

    private fun whole(j: Job, mine: Int, given: WebResponse?) {
        if (j.reel.isNotEmpty()) { pieced(j, mine); return }
        var first = given
        // Going on where it stopped only works for the same file on a server that can do that.
        val goOn = first == null && j.ranges && j.parts.isNotEmpty() && j.file?.let { f -> runCatching { files.openFileDescriptor(f, "rw")?.close() != null }.getOrDefault(false) } == true
        if (!goOn) {
            j.file?.let(::remove)
            if (first == null) { first = fetch(j.url, j); if (first.statusCode !in 200..299) throw Told("The site answered ${first.statusCode}"); learn(j, first) }
            j.file = place(j)
            val n = if (!j.ranges || j.size < BIG) 1 else if (Prefs.connections > 0) Prefs.connections else 4
            val step = j.size / n
            j.parts = if (n == 1) listOf(Part(0, if (j.size > 0) j.size else Long.MAX_VALUE)) else List(n) { Part(it * step, if (it == n - 1) j.size else (it + 1) * step) }
        }
        val fd = files.openFileDescriptor(j.file!!, "rw") ?: throw Told("The file can’t be written")
        fd.use {
            val out = FileOutputStream(fd.fileDescriptor).channel
            if (!goOn && j.size > 0 && runCatching { app.getSystemService(android.os.storage.StorageManager::class.java).getAllocatableBytes(android.os.storage.StorageManager.UUID_DEFAULT) < j.size }.getOrDefault(false)) throw Told("There is not enough room on the phone")
            var broken: Throwable? = null
            val rest = j.parts.filter { it.at < it.to }
            val runners = rest.mapIndexed { i, p -> java.util.concurrent.FutureTask<Unit> {
                try { part(j, mine, p, out, if (!goOn && i == 0) first else null) } catch (e: Throwable) { if (broken == null) broken = e; throw e }
            } }
            runners.drop(1).forEach(work::execute)
            runners.firstOrNull()?.run()
            var last = j.done
            for (r in runners) while (!r.isDone) { Thread.sleep(200); j.speed = ((j.done - last) * 5 + j.speed * 4) / 5; last = j.done; if (broken is Stopped) break }
            broken?.let { throw it }
        }
        if (j.run != mine) throw Stopped()
        if (j.size > 0 && j.done != j.size) throw Told("The file is not whole")
        j.size = j.done
        j.name = finish(j.file!!, j.name)
        look(j)
    }

    /** One connection. When it breaks off it is tried again from where it was. */
    private fun part(j: Job, mine: Int, p: Part, out: java.nio.channels.FileChannel, given: WebResponse?) {
        var tries = 0
        var now = given
        while (p.at < p.to) {
            val before = p.at
            try {
                val r = now ?: if (!j.ranges) throw Told("The connection broke off") else fetch(j.url, j, "Range" to "bytes=${p.at}-${p.to - 1}", "If-Range" to j.mark).also { r ->
                    if (r.statusCode != 206 || r.head("content-range")?.startsWith("bytes ${p.at}-") != true) { runCatching { r.body?.close() }; throw Told("The file on the site has changed") }
                }
                now = null
                r.setReadTimeoutMillis(60_000)
                read(j, mine, p, out, r.body ?: throw IOException("nothing in the answer"))
                if (p.to == Long.MAX_VALUE) p.to = p.at // its end was not known before
            } catch (e: IOException) {
                now = null
                if (e is Told || e is Stopped || !j.ranges) throw e
                tries = if (p.at > before) 1 else tries + 1
                if (tries > 4) throw e
                Thread.sleep(1000L * tries)
            }
            if (j.run != mine) throw Stopped()
        }
    }

    private fun read(j: Job, mine: Int, p: Part, out: java.nio.channels.FileChannel, body: InputStream) = body.use {
        val b = ByteArray(1 shl 16)
        while (p.at < p.to) {
            if (j.run != mine) throw Stopped()
            val n = body.read(b, 0, minOf(b.size.toLong(), p.to - p.at).toInt())
            if (n < 0) break
            wait(n)
            var from = 0
            while (from < n) from += out.write(ByteBuffer.wrap(b, from, n - from), p.at + from)
            p.at += n
        }
    }

    private var free = 0L // when the next piece may come, for the speed limit
    private fun wait(n: Int) {
        val limit = Prefs.speedLimit * 1024L
        if (limit <= 0) return
        val until = synchronized(this) { free = maxOf(free, System.nanoTime()) + n * 1_000_000_000L / limit; free }
        val left = (until - System.nanoTime()) / 1_000_000
        if (left > 5) Thread.sleep(left.coerceAtMost(2000))
    }

    // --- When it is done ---

    private fun look(j: Job) {
        if (Prefs.webpToJpg) runCatching { ordinary(j) }
        val f = j.file ?: return
        val found = files.openInputStream(f)?.use { Files.read(it) } ?: return
        j.hash = found.sha256
        Files.better(j.name, found.start)?.let { n -> rename(f, n)?.let { (to, now) -> j.file = to; j.name = now; j.type = typeOf(now) } }
        // A page under the name of a film, whatever the site called it.
        if (j.type.startsWith("video/") && Files.real(found.start) == "html") { j.file?.let(::remove); j.file = null; j.parts = emptyList(); throw Told("The site sent a page instead of the video") }
        val kind = Files.kind(found.start, j.name)
        var words = ""
        if (kind != null) { words = kind; j.harmful = true }
        if (Prefs.checkFiles && j.size > 0) {
            val known = runCatching { Files.known(found.sha256) { url -> web.fetch(WebRequest.Builder(url).header("Accept", "application/dns-json").build(), GeckoWebExecutor.FETCH_FLAGS_ANONYMOUS).poll(15_000)?.takeIf { it.statusCode == 200 }?.body?.use { String(it.readNBytesUpTo(20_000)) } } }.getOrNull()
            when {
                known == null -> if (words.isEmpty()) words = "The list of harmful files can’t be reached, so it was not checked."
                known > 0 || Files.isTest(found.start) -> { j.harmful = true; words = "A known harmful file: $known% of the virus scanners asked recognise it. Don’t open it." }
                words.isEmpty() -> words = "Not on the list of known harmful files."
            }
        }
        if (!j.harmful && j.name.substringAfterLast('.', "").lowercase() in Files.RUNS) words = "$words It can run programs: open it only if you trust where it came from.".trim()
        j.verdict = words
    }

    /** WebP and AVIF pictures become a JPG that opens everywhere, or a PNG when they are see-through. Moving ones stay. */
    private fun ordinary(j: Job) {
        if (j.type !in setOf("image/webp", "image/avif") || j.size > 40_000_000) return
        var moving = false
        val b = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(files, j.file!!)) { d, i, _ -> moving = i.isAnimated; d.allocator = android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE }
        if (moving) return
        val clear = b.hasAlpha()
        var name = j.name.substringBeforeLast('.') + if (clear) ".png" else ".jpg"
        val to = place(j, name, if (clear) "image/png" else "image/jpeg")
        try { files.openOutputStream(to)!!.use { b.compress(if (clear) android.graphics.Bitmap.CompressFormat.PNG else android.graphics.Bitmap.CompressFormat.JPEG, 92, it) }; name = finish(to, name) } catch (e: Exception) { remove(to); return }
        remove(j.file!!)
        j.file = to; j.name = name; j.type = typeOf(name)
        j.size = files.openAssetFileDescriptor(to, "r")?.use { it.length } ?: j.size
        j.parts = listOf(Part(0, j.size, j.size))
    }

    /** Saves something the app made itself. */
    fun keep(name: String, type: String, write: (java.io.OutputStream) -> Unit, then: (Job?) -> Unit) = work.execute {
        val j = Job(next++, "", name, 0, type)
        val ok = runCatching {
            val to = place(name, type, folder(j))
            j.file = to
            try { files.openOutputStream(to)!!.use(write) } catch (e: Throwable) { files.delete(to, null, null); throw e }
            j.name = finish(to, name)
            j.size = files.openAssetFileDescriptor(to, "r")?.use { it.length } ?: 0
            j.parts = listOf(Part(0, j.size, j.size)); j.state = State.DONE
        }.onFailure { android.util.Log.w("Constellations", "could not save", it) }.isSuccess
        main.post { if (ok) { jobs.add(0, j); save() }; then(if (ok) j else null) }
    }

    /** Takes files off the list that were deleted elsewhere. `then` only when there were any. */
    fun tidy(then: () -> Unit) {
        val there = jobs.filter { it.state == State.DONE && it.file != null }
        work.execute {
            val gone = there.filter { j -> try { files.openFileDescriptor(j.file!!, "r")?.close(); false } catch (_: java.io.FileNotFoundException) { true } catch (_: Exception) { false } }
            if (gone.isNotEmpty()) main.post { jobs.removeAll(gone.toSet()); save(); then() }
        }
    }

    // --- The private folder ---

    /**
     * Into the private folder, or out of it. The old file goes only once the new one is whole and the list on the disk
     * knows it, so that nothing is lost when the phone is switched off on the way. `then` gets whether it worked.
     */
    fun move(j: Job, inside: Boolean, then: (Boolean) -> Unit) {
        val from = j.file
        if (from == null || j.state != State.DONE || j.locked == inside) { then(false); return }
        val name = j.name
        work.execute {
            var to: Uri? = null
            val got = runCatching {
                val size = files.openAssetFileDescriptor(from, "r")!!.use { it.length }
                if (inside) {
                    val end = File(safe, "${j.id}-${name.replace('/', '_').takeLast(120)}"); val part = File(end.path + PART)
                    try { files.openInputStream(from)!!.use { i -> FileOutputStream(part).use { o -> i.copyTo(o, 1 shl 16); o.fd.sync() } }; if (part.length() != size || !part.renameTo(end)) throw IOException("not whole") } catch (e: Throwable) { part.delete(); throw e }
                    to = Uri.fromFile(end); name
                } else {
                    val end = place(name, j.type, folder(j)).also { to = it }
                    val n = files.openFileDescriptor(end, "rw")!!.use { d -> val o = FileOutputStream(d.fileDescriptor); files.openInputStream(from)!!.use { it.copyTo(o, 1 shl 16) }.also { d.fileDescriptor.sync() } }
                    if (n != size) throw IOException("not whole")
                    finish(end, name)
                }
            }.onFailure { android.util.Log.w("Constellations", "could not move", it) }.getOrNull()
            main.post {
                if (got == null || j !in jobs) { to?.let { t -> work.execute { remove(t) } }; then(false); return@post }
                j.file = to; j.name = got; j.locked = inside
                val t = text()
                work.execute { if (runCatching { write(t) }.isSuccess) remove(from) }
                then(true)
            }
        }
    }

    /**
     * Files from the gallery or another folder, moved in here. Each is copied, checked and written into the list before the
     * old one goes. `then` gets how many came, and the old ones that Android wants the owner's word for first.
     */
    fun bring(from: List<Uri>, inside: Boolean, then: (Int, List<Uri>) -> Unit) = work.execute {
        var came = 0; val left = ArrayList<Uri>()
        for (f in from) runCatching {
            val about = files.query(f, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
            var name = Address.fileName("attachment; filename=\"${(about ?: "file").replace("\"", "")}\"", "", files.getType(f), MimeTypeMap.getSingleton()::getExtensionFromMimeType)
            files.openInputStream(f)!!.use { it.readNBytesUpTo(4096) }.let { s -> Files.better(name, s)?.let { name = it } }
            val j = Job(synchronized(this) { next++ }, "", name, 0, typeOf(name)).apply { locked = inside }
            val hash = java.security.MessageDigest.getInstance("SHA-256")
            if (inside) {
                val end = File(safe, "${j.id}-${name.replace('/', '_').takeLast(120)}"); val part = File(end.path + PART)
                try { files.openInputStream(f)!!.use { i -> java.security.DigestInputStream(i, hash).use { d -> FileOutputStream(part).use { o -> d.copyTo(o, 1 shl 17); o.fd.sync() } } }; if (!part.renameTo(end)) throw IOException("no place") } catch (e: Throwable) { part.delete(); throw e }
                j.file = Uri.fromFile(end)
            } else {
                val end = place(j).also { j.file = it }
                try { files.openFileDescriptor(end, "rw")!!.use { d -> files.openInputStream(f)!!.use { i -> java.security.DigestInputStream(i, hash).copyTo(FileOutputStream(d.fileDescriptor), 1 shl 17) }; d.fileDescriptor.sync() }; j.name = finish(end, name) } catch (e: Throwable) { remove(end); throw e }
            }
            // Read back from where it lies now: the old one only goes when both are the same.
            val sum = hash.digest().joinToString("") { "%02x".format(it) }
            if (files.openInputStream(j.file!!)!!.use { Files.read(it) }.sha256 != sum) { remove(j.file!!); throw IOException("not whole") }
            j.size = files.openAssetFileDescriptor(j.file!!, "r")!!.use { it.length }
            j.hash = sum; j.parts = listOf(Part(0, j.size, j.size)); j.state = State.DONE
            val known = java.util.concurrent.FutureTask { jobs.add(0, j); text() }
            main.post(known); write(known.get())
            came++
            if (!gone(f)) left += f
        }.onFailure { android.util.Log.w("Constellations", "could not bring", it) }
        main.post { then(came, left) }
    }
    private fun gone(f: Uri) = runCatching { android.provider.DocumentsContract.isDocumentUri(app, f) && android.provider.DocumentsContract.deleteDocument(files, f) }.getOrDefault(false)

    companion object { private const val PART = ".part"; const val BIG = 8L * 1024 * 1024 }
}
