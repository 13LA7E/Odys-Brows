package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Paint
import android.text.format.DateUtils
import android.text.format.Formatter
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import org.mozilla.geckoview.WebResponse

/** How far something is, as a thin line. */
@SuppressLint("ViewConstructor")
class Line(c: Context) : View(c) {
    var share = 0f
        set(v) { if (field != v) { field = v; invalidate() } }
    private val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeWidth = dp(2f); strokeCap = Paint.Cap.ROUND }
    override fun onDraw(c: Canvas) { val y = height / 2f; p.color = 0x24FFFFFF; c.drawLine(dp(1f), y, width - dp(1f), y, p); p.color = Look.ACCENT; if (share > 0) c.drawLine(dp(1f), y, dp(1f) + (width - dp(2f)) * share.coerceAtMost(1f), y, p) }
}

private fun MainActivity.size(n: Long) = Formatter.formatShortFileSize(this, n)
private fun MainActivity.note(j: Downloads.Job): String = when (j.state) {
    Downloads.State.WAITING -> if (Prefs.wifiOnly) "Waits for Wi-Fi or its turn" else "Waits for its turn"
    Downloads.State.RUNNING -> (if (j.size > 0) "${size(j.done)} of ${size(j.size)}" else size(j.done)) + (if (j.size > 0 && j.done >= j.size) ", being checked" else if (j.speed > 0) ", ${size(j.speed)} a second" + (if (j.size > 0) ", ${DateUtils.formatElapsedTime((j.size - j.done) / j.speed)} left" else "") else "")
    Downloads.State.PAUSED -> "Paused" + if (j.size > 0) " at ${j.done * 100 / j.size}%" else ""
    Downloads.State.FAILED -> j.why.ifEmpty { "Not finished" }
    Downloads.State.DONE -> listOf(size(j.size), Address.site(j.page.ifEmpty { j.url }), (if (System.currentTimeMillis() - j.time < 60_000) "just now" else DateUtils.getRelativeTimeSpanString(j.time).toString())).filter { it.isNotEmpty() }.joinToString("  ") + if (j.verdict.isEmpty()) "" else "\n${j.verdict}"
}

fun MainActivity.downloadsPage() {
    val d = MainActivity.downloads!!
    sheets.open("Downloads", { d.watcher = ::downloaded }) {
        val rows = HashMap<Downloads.Job, Pair<TextView, Line>>()
        lateinit var list: Sheet
        var typed = ""
        fun fill() {
            list.removeAllViews(); rows.clear()
            val seen = d.jobs.filter { it.state == Downloads.State.DONE && !it.locked }
            if (typed.isNotBlank()) {
                val found = d.jobs.filter { !it.locked && typed.trim().lowercase() in "${it.name} ${it.page}".lowercase() }
                for (j in found) if (j.state == Downloads.State.DONE) list.file(j, seen) else unfinished(list, j, rows)
                if (found.isEmpty()) list.words("Nothing found.")
                return
            }
            for (j in d.jobs) if (j.state != Downloads.State.DONE && !j.locked) unfinished(list, j, rows)
            list.tiles(GROUPS.mapNotNull { g -> val l = seen.filter { group(it) == g }; if (l.isEmpty()) null else Tile(g, l.size, l.sumOf { it.size.coerceAtLeast(0) }) }) { filesPage(it) }
            if (seen.isNotEmpty()) { list.group("Latest"); seen.take(8).forEach { list.file(it, seen) }; if (seen.size > 8) list.link("All ${seen.size} files") { filesPage("") } }
            if (d.jobs.none { !it.locked }) list.words("Files you download are listed here.")
        }
        if (d.jobs.size > 5) field("", "Search downloads", "") { typed = it; fill() }
        list = part()
        fill()
        d.watcher = { fill() }
        d.tidy { if (list.isAttachedToWindow) fill() }
        post(object : Runnable { override fun run() { if (!isAttachedToWindow) return; for ((j, v) in rows) { v.first.text = note(j); if (j.size > 0) v.second.share = j.done / j.size.toFloat() }; postDelayed(this, 1000) } })
        group("More")
        link("Add files", "From the gallery or another folder. They move here and are gone from there.", Look.PLUS) { bring(false) }
        link("Private folder", "Opens with your fingerprint or screen lock.", Look.LOCK) { safePage() }
        link("From an address", "Type or paste where the file is.", Look.PLUS) {
            val f = cards.field("https://", ""); f.inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_URI
            cards.question("Download from an address", "", listOf(f), listOf("Cancel" to {}, "Download" to { val u = f.text.toString().trim().let { if (Address.isWeb(it)) it else "https://$it" }; if (Address.host(u).isEmpty()) say("That is not an address") else fetchFile(u, "") }))
        }
        link("Android’s Downloads folder", "", Look.SHARE) { start(Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS)) }
        link("Settings for downloads", "", Look.TUNE) { downloadSettings() }
        if (d.jobs.any { !it.running && !it.locked }) link("Clear the list", "The files stay.", Look.TRASH) { d.jobs.filter { !it.locked }.filter { it.state == Downloads.State.DONE || it.state == Downloads.State.FAILED }.forEach { d.drop(it, false) }; sheets.refresh() }
    }
}

/** A file that is still coming in, or that stopped on its way. */
private fun MainActivity.unfinished(list: Sheet, j: Downloads.Job, rows: HashMap<Downloads.Job, Pair<TextView, Line>>) {
    val d = MainActivity.downloads!!
    val go = when (j.state) {
        Downloads.State.RUNNING, Downloads.State.WAITING -> button("Pause ${j.name}", Icon(this, Look.PAUSE, 20, Look.SOFT)) { d.pause(j) }
        else -> button("Go on with ${j.name}", Icon(this, Look.RELOAD, 20, Look.ACCENT)) { d.resume(j) }
    }.apply { layoutParams = LinearLayout.LayoutParams(dp(48), dp(48)) }
    val r = list.row(j.name, note(j), Icon(this, sign(group(j)), 20, Look.SOFT), go, act = { held(j) }, hold = { held(j) })
    val col = r.getChildAt(1) as LinearLayout
    val note = col.getChildAt(1) as TextView
    if (j.state == Downloads.State.RUNNING || j.state == Downloads.State.PAUSED) { val l = Line(this); col.addView(l, LinearLayout.LayoutParams(-1, dp(10)).apply { topMargin = dp(2) }); if (j.size > 0) l.share = j.done / j.size.toFloat(); rows[j] = note to l }
}

// --- By kind ---

private val GROUPS = listOf("Videos", "Music", "Pictures", "Documents", "Other")
private fun group(j: Downloads.Job) = Files.group(j.name, j.type).takeIf { it in GROUPS } ?: "Other"
private fun sign(group: String) = when (group) { "Videos" -> Look.VIDEO; "Music" -> Look.MUSIC; "Pictures" -> Look.PICTURE; "Documents" -> Look.PAGE; else -> Look.SAVE }
private class Tile(val name: String, val files: Int, val size: Long)

/** The kinds, two beside each other. */
private fun Sheet.tiles(all: List<Tile>, open: (String) -> Unit) {
    for (two in all.chunked(2)) {
        val line = LinearLayout(context).apply { setPadding(dp(18), dp(6), dp(18), dp(6)) }
        for (t in two) line.addView(LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL; setPadding(dp(16), dp(16), dp(16), dp(16))
            background = context.press(round(Look.SURFACE, dp(20f)), dp(20f))
            val note = "${t.files} ${if (t.files == 1) "file" else "files"}, ${Formatter.formatShortFileSize(context, t.size)}"
            addView(ImageView(context).apply { setImageDrawable(Icon(context, sign(t.name), 22, Look.ACCENT)) }, dp(22), dp(22))
            addView(context.text(t.name, 15f, Look.STRONG, 500).apply { setPadding(0, dp(14), 0, dp(4)) })
            addView(context.text(note, 12.5f, Look.MUTED))
            contentDescription = "${t.name}, $note"
            setOnClickListener { open(t.name) }
        }, LinearLayout.LayoutParams(0, -2, 1f).apply { marginStart = dp(6); marginEnd = dp(6) })
        if (two.size == 1) line.addView(View(context), LinearLayout.LayoutParams(0, 1, 1f).apply { marginStart = dp(6); marginEnd = dp(6) })
        addView(line)
    }
}

/** All files of one kind ("" for all of them). */
private fun MainActivity.filesPage(kind: String) {
    val d = MainActivity.downloads!!
    sheets.open(kind.ifEmpty { "All files" }) {
        lateinit var list: Sheet
        var typed = ""
        fun fill() {
            list.removeAllViews()
            val all = d.jobs.filter { it.state == Downloads.State.DONE && !it.locked && (kind.isEmpty() || group(it) == kind) && typed.trim().lowercase() in "${it.name} ${it.page}".lowercase() }.let { l ->
                when (Prefs.sortFiles) { "Name" -> l.sortedBy { it.name.lowercase() }; "Size" -> l.sortedByDescending { it.size }; else -> l }
            }
            if (kind == "Pictures") list.pictures(all) else all.forEach { list.file(it, all) }
            if (all.isEmpty()) list.words(if (typed.isBlank()) "Nothing here any more." else "Nothing found.")
        }
        if (d.jobs.count { !it.locked && (kind.isEmpty() || group(it) == kind) } > 5) field("", "Search", "") { typed = it; fill() }
        choice("Sorted by", "", listOf("Newest", "Name", "Size"), Prefs.sortFiles) { Prefs.sortFiles = it }
        list = part()
        fill()
    }
}

/** Asks for the fingerprint or the screen lock, then shows what is in the private folder. It closes when the app is left. */
private fun MainActivity.safePage() = vault.unlock(this, "Open the private folder") { yes -> if (yes) {
    val d = MainActivity.downloads!!
    secret(true)
    sheets.open(SAFE, { secret(false); d.watcher = ::downloaded }) {
        lateinit var list: Sheet
        val rows = HashMap<Downloads.Job, Pair<TextView, Line>>()
        fun fill() {
            list.removeAllViews(); rows.clear()
            val all = d.jobs.filter { it.locked && it.state == Downloads.State.DONE }
            for (j in d.jobs) if (j.locked && j.state != Downloads.State.DONE) unfinished(list, j, rows)
            all.filter { group(it) == "Pictures" }.let { if (it.isNotEmpty()) { list.pictures(it); list.addView(View(context), LinearLayout.LayoutParams(1, dp(10))) } }
            for (j in all) if (group(j) != "Pictures") list.file(j, all)
            if (rows.isEmpty() && all.isEmpty()) list.words("Nothing here yet. Hold a file in Downloads and choose “Move to the private folder”, or choose “Privately” when you download something, or add files that are on the phone already.")
        }
        link("Add files", "From the gallery or another folder. They move in here and are gone from there.", Look.PLUS) { bring(true) }
        list = part(); fill()
        d.watcher = { fill() }
        post(object : Runnable { override fun run() { if (!isAttachedToWindow) return; for ((j, v) in rows) { v.first.text = note(j); if (j.size > 0) v.second.share = j.done / j.size.toFloat() }; postDelayed(this, 1000) } })
        words("These files are kept inside the app: not in the gallery, not in the file manager, and not open to other apps. They are not in the app’s backup. If you remove the app, or delete its data in Android, they are gone.", 13f)
    }
} }
const val SAFE = "Private folder"

/** Files that are on the phone already move in here: into the private folder, or to the downloads. */
private fun MainActivity.bring(inside: Boolean) = pickFiles(arrayOf("video/*", "audio/*", "image/*", "application/pdf"), true) { l -> if (l.isNotEmpty()) {
    say(if (l.size == 1) "Moving the file" else "Moving ${l.size} files")
    MainActivity.downloads!!.bring(l, inside) { came, left ->
        if (sheets.isOpen) sheets.refresh()
        val where = if (inside) "in the private folder" else "in Downloads"
        fun told(gone: Boolean) = say(if (came == 0) "They could not be moved; nothing was changed" else "${if (came == 1) "One file is" else "$came files are"} $where" + (if (came < l.size) ", ${l.size - came} could not be moved" else "") + if (gone) "" else ". The old ${if (left.size == 1) "one is" else "ones are"} still in their place")
        if (left.isEmpty()) told(true) else delete(left) { yes -> told(yes) }
    }
} }


/** A file that is there: its picture, its name and what is known about it. `all`: what stands around it, to play one after the other. */
private fun Sheet.file(j: Downloads.Job, all: List<Downloads.Job>) {
    val ui = context as MainActivity
    val g = group(j)
    val film = g == "Videos"
    val r = LinearLayout(context).apply { gravity = Gravity.CENTER_VERTICAL; minimumHeight = dp(64); setPadding(dp(24), dp(8), dp(8), dp(8)); background = context.press(null, 0f) }
    val box = FrameLayout(context).apply { background = round(Look.SURFACE, dp(10f)); clipToOutline = true }
    val picture = ImageView(context).apply { scaleType = ImageView.ScaleType.CENTER; setImageDrawable(if (j.harmful) Icon(context, Look.SHIELD, 20, Look.DANGER) else Icon(context, sign(g), 20, Look.SOFT)) }
    box.addView(picture, FrameLayout.LayoutParams(-1, -1))
    val long = context.text("", 11.5f, Look.STRONG, 500).apply { background = round(0xB3000000.toInt(), dp(6f)); setPadding(dp(5), dp(3), dp(5), dp(3)); visibility = View.GONE; fontFeatureSettings = "tnum" }
    if (film) {
        box.addView(long, FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.END).apply { setMargins(0, 0, dp(5), dp(5)) })
        if (j.seen > 0 && j.length > 0) box.addView(View(context).apply { setBackgroundColor(Look.ACCENT) }, FrameLayout.LayoutParams((dp(112) * j.seen / j.length).toInt(), dp(2), Gravity.BOTTOM))
    }
    r.addView(box, LinearLayout.LayoutParams(dp(if (film) 112 else 48), dp(if (film) 64 else 48)).apply { marginEnd = dp(14) })
    val col = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
    col.addView(context.text(j.name, 15f, Look.TEXT, oneLine = false).apply { maxLines = 2; ellipsize = android.text.TextUtils.TruncateAt.END })
    val words = if (j.harmful) ui.note(j) else ui.note(j).substringBefore('\n')
    col.addView(context.text(words, 12.5f, if (j.harmful) Look.DANGER else Look.MUTED, oneLine = false).apply { setPadding(0, dp(4), 0, 0) })
    r.addView(col, LinearLayout.LayoutParams(0, -2, 1f))
    r.addView(context.button("More about ${j.name}", Icon(context, Look.MORE, 20, Look.MUTED)) { ui.held(j) }, dp(48), dp(48))
    r.contentDescription = "${j.name}, $words"
    r.setOnClickListener { ui.openDone(j, all) }
    r.setOnLongClickListener { ui.held(j); true }
    addView(r)
    Thumbs.put(picture, j) { if (film && j.length > 0) { long.text = clock(j.length); long.visibility = View.VISIBLE } }
}

/** Pictures side by side. */
private fun Sheet.pictures(all: List<Downloads.Job>) {
    val ui = context as MainActivity
    val across = if (resources.configuration.screenWidthDp > 600) 5 else 3
    for (some in all.chunked(across)) {
        val line = LinearLayout(context).apply { setPadding(dp(22), 0, dp(22), 0) }
        for (i in 0 until across) {
            val j = some.getOrNull(i)
            val v = object : ImageView(context) { override fun onMeasure(w: Int, h: Int) = super.onMeasure(w, w) }
            line.addView(v, LinearLayout.LayoutParams(0, -2, 1f).apply { setMargins(dp(2), dp(2), dp(2), dp(2)) })
            if (j == null) continue
            v.background = round(Look.SURFACE, dp(10f)); v.clipToOutline = true; v.scaleType = ImageView.ScaleType.CENTER
            v.setImageDrawable(if (j.harmful) Icon(context, Look.SHIELD, 20, Look.DANGER) else Icon(context, Look.PICTURE, 20, Look.SOFT))
            v.foreground = context.press(null, dp(10f))
            v.contentDescription = j.name
            v.setOnClickListener { ui.openDone(j, all) }
            v.setOnLongClickListener { ui.held(j); true }
            Thumbs.put(v, j)
        }
        addView(line)
    }
}

/** Which of our own pages shows a file: "pdf", "pictures" or none. */
private fun page(j: Downloads.Job) = when (j.type) { "application/pdf" -> "pdf"; "image/jpeg", "image/png", "image/webp", "image/gif", "image/avif" -> "pictures"; else -> "" }
private fun plays(j: Downloads.Job) = group(j).let { it == "Videos" || it == "Music" }
private fun MainActivity.openHere(j: Downloads.Job, all: List<Downloads.Job> = listOf(j)) {
    val f = j.file
    when {
        f == null -> openFile(j)
        plays(j) -> { val list = all.filter { it === j || group(it) == group(j) && it.file != null && it.locked == j.locked && !it.harmful && it.state == Downloads.State.DONE }; player.open(FilePlay(this, list, list.indexOf(j))); if (!j.locked) Sound.begin(this) }
        page(j).isNotEmpty() -> workPage(page(j), j.name to f, j.locked)
        j.locked -> say("To open it with another app, move it back to Downloads first")
        else -> openFile(j)
    }
}
private fun MainActivity.openDone(j: Downloads.Job, all: List<Downloads.Job> = listOf(j)) { if (j.harmful) cards.question("Open ${j.name}?", j.verdict, buttons = listOf("Open anyway" to { openHere(j) }, "Delete" to { MainActivity.downloads!!.drop(j, true); sheets.refresh() }, "Cancel" to {})) else openHere(j, all) }

private fun MainActivity.held(j: Downloads.Job) {
    val d = MainActivity.downloads!!
    val col = cards.column()
    col.addView(text(j.name, 15f, Look.TEXT, 500, oneLine = false).apply { setPadding(dp(18), dp(18), dp(18), dp(6)) })
    fun item(icon: String, name: String, act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name) { cards.close(true); act() })
    if (j.state == Downloads.State.DONE) {
        item(if (plays(j)) Look.PLAY else Look.UP, if (plays(j)) "Play" else "Open") { openDone(j) }
        if ((page(j).isNotEmpty() || plays(j)) && !j.harmful && !j.locked) item(Look.SHARE, "Open with another app") { openFile(j) }
        if (!j.locked) j.file?.let { f -> item(Look.SHARE, "Share") { start(Intent.createChooser(Intent(Intent.ACTION_SEND).setType(j.type).putExtra(Intent.EXTRA_STREAM, f).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null)) } }
        if (j.hash.isNotEmpty()) item(Look.SHIELD, "Compare its SHA-256") {
            val f = cards.field("The one the site gives", "")
            cards.question("SHA-256", j.hash.chunked(8).joinToString(" "), listOf(f), listOf("Copy" to { copy(j.hash) }, "Compare" to { val a = f.text.filter { it.isLetterOrDigit() }.toString().lowercase(); if (a.isNotEmpty()) cards.question(if (a == j.hash) "They are the same" else "They are different", if (a == j.hash) "This is the file the site means." else "This is not the file that the site means, or it was damaged on its way.", buttons = listOf("OK" to {})) }))
        }
    } else if (j.running) item(Look.CLOSE, "Pause") { d.pause(j) } else item(Look.RELOAD, "Go on") { d.resume(j) }
    if (j.url.isNotEmpty()) item(Look.COPY, "Copy the address") { copy(j.url) }
    if (j.state == Downloads.State.DONE) item(Look.LOCK, if (j.locked) "Move back to Downloads" else "Move to the private folder") {
        fun go() = d.move(j, !j.locked) { ok -> say(if (!ok) "It could not be moved" else if (j.locked) "In the private folder" else "Back in Downloads"); if (sheets.isOpen) sheets.refresh() }
        if (!j.locked && !vault.possible(this)) say("Set a screen lock in Android first") else go()
    }
    if (j.state == Downloads.State.DONE && !j.locked) item(Look.CLOSE, "Take off the list") { d.drop(j, false); if (sheets.isOpen) sheets.refresh() }
    item(Look.TRASH, if (j.state == Downloads.State.DONE) "Delete the file" else "Cancel the download") { d.drop(j, true); if (sheets.isOpen) sheets.refresh() }
    cards.open(col)
}

/** Fetches a file that no page is loading. */
fun MainActivity.fetchFile(url: String, page: String, ask: Boolean = true, film: String = "") {
    val private = tabs.active.private
    MainActivity.downloads!!.ask(url, page, private, film.isNotEmpty()) { r ->
        val kind = r?.headers?.entries?.find { it.key.equals("content-type", true) }?.value
        when {
            r == null -> if (film.isNotEmpty()) askPage(url, film) else say("Nothing could be fetched there")
            // Some sites answer anyone but their own player with a page.
            film.isNotEmpty() && Address.isPage(kind) -> { runCatching { r.body?.close() }; askPage(url, film) }
            else -> offer(r, page, private, ask, called = film)
        }
    }
}

/** Some sites want to know which of their pages asks, and only the page can tell them: it starts the download itself. */
private fun MainActivity.askPage(url: String, film: String) {
    val a = Asked(film)
    awaited = a
    Engine.ask("player", "to" to "save", "value" to url) { }
    root.postDelayed({ if (awaited === a) { awaited = null; say("The site didn’t hand out the video") } }, 15_000)
}
/** A film that the page was asked to download. */
class Asked(val film: String)

/** What the page in front plays, as files: which there are, and which of them to keep. */
fun MainActivity.films(t: Tab) = Engine.ask("films", wait = 5000) { a ->
    val list = a.optJSONArray("list")?.let { l -> (0 until minOf(l.length(), 40)).mapNotNull(l::optJSONObject) } ?: emptyList()
    val title = a.optString("title").ifBlank { t.name }.take(200)
    val own = a.optString("source").takeIf(Address::isWeb)
    // A player in a frame asks in the name of that frame's site.
    val from = a.optString("page").takeIf(Address::isWeb) ?: t.url
    val files = (listOfNotNull(own) + list.filter { it.optString("kind") == "file" }.map { it.optString("url") }).filter(Address::isWeb).distinct()
    val lists = list.filter { it.optString("kind") == "list" }.map { it.optString("url") }.filter(Address::isWeb)
    val sizes = list.associate { it.optString("url") to it.optLong("size") }
    fun choose(streams: List<Stream.Quality>, why: String) {
        class Way(val name: String, val note: String, val go: () -> Unit)
        fun keep(q: Stream.Quality) {
            fun go(safe: Boolean) { MainActivity.downloads!!.start(q, title, from, t.private, safe); say(if (safe) "Downloading privately" else "Downloading the video", "Show") { downloadsPage() } }
            cards.question("Download the video?", "$title\n\n${q.name}, from ${Address.site(t.url)}. It comes in pieces and is saved as one MP4 file.", buttons = listOfNotNull("Cancel" to {}, if (vault.possible(this)) "Privately" to { go(true) } else null, "Download" to { go(false) }))
        }
        val ways = files.map { u -> Way(if (u == own) "The video that plays" else u.substringBefore('?').substringAfterLast('/').take(60).ifEmpty { Address.site(u) }, (sizes[u] ?: 0).let { if (it > 0) Formatter.formatShortFileSize(this, it) else "MP4" }) { fetchFile(u, from, film = title) } } +
            streams.map { q -> Way(q.name, "MP4") { keep(q) } }
        when {
            ways.isEmpty() -> say(why.ifEmpty { if (Address.host(t.url).endsWith("youtube.com")) "YouTube doesn’t hand out its videos as files" else if (a.optBoolean("guarded")) "This video is copy-protected and can’t be saved" else "No video that can be saved was found. Let it play for a moment, then try again" })
            ways.size == 1 -> ways[0].go()
            else -> {
                val col = cards.column()
                col.addView(text("Download the video", 15f, Look.TEXT, 500).apply { setPadding(dp(18), dp(18), dp(18), dp(8)) })
                for (w in ways.take(8)) col.addView(cards.item(Icon(this, Look.VIDEO, 20, Look.SOFT), w.name, w.note) { cards.close(true); w.go() })
                cards.open(col)
            }
        }
    }
    if (lists.isEmpty()) choose(emptyList(), "") else MainActivity.downloads!!.qualities(lists, from, t.private, ::choose)
}

/** The question before a download, after its address was looked up in the danger lists. */
fun MainActivity.offer(r: WebResponse, page: String, private: Boolean, ask: Boolean = true, end: String = "", safe: Boolean = false, called: String = "", once: Boolean = false) {
    val d = MainActivity.downloads!!
    val j = d.describe(r, page, private, end, called).also { it.locked = safe }
    val no = { runCatching { r.body?.close() }; Unit }
    val from = Address.site(r.uri).ifEmpty { Address.site(page) }
    fun go() {
        say("Downloading ${if (j.locked) "privately" else j.name}", "Show") { downloadsPage() }
        d.start(r, j, once)
        if (android.os.Build.VERSION.SDK_INT >= 33 && Prefs.note("notify").isEmpty()) { Prefs.note("notify", "asked"); askAndroid(listOf(android.Manifest.permission.POST_NOTIFICATIONS)) { } }
    }
    var told = false
    fun question(danger: String) {
        if (told) return
        told = true
        if (danger.isEmpty() && !ask) { go(); return }
        val kind = j.name.substringAfterLast('.', "").lowercase()
        val about = (if (j.size > 0) "${size(j.size)} from $from" else "From $from") + when {
            danger.isNotEmpty() -> "\n\nThis address is reported for ${if (danger == "phishing") "stealing passwords" else "spreading harmful programs"}. Better leave it."
            kind == "apk" -> "\n\nThis is an app. Only keep it if you trust the site."
            kind in Files.RUNS -> "\n\nThis file can run programs on a computer. Only keep it if you trust the site."
            else -> ""
        }
        cards.question("Download ${j.name}?", about, buttons = if (danger.isEmpty()) listOfNotNull("Cancel" to no, if (vault.possible(this)) "Privately" to { j.locked = true; go() } else null, "Download" to ::go) else listOf("Download anyway" to ::go, "Cancel" to no), closed = no)
    }
    Engine.ask("danger", "url" to r.uri) { a -> question(a.optString("what")) }
    root.postDelayed({ question("") }, 1500) // the lists may still be on their way
}

/** Says what became of a download, wherever the owner is by then. */
fun MainActivity.downloaded(j: Downloads.Job) {
    if (isDestroyed) return
    when {
        // What is in the private folder is not named outside of it.
        j.locked -> if (!j.running && j.state != Downloads.State.PAUSED && sheets.top != SAFE) say(if (j.state == Downloads.State.DONE) "Saved in the private folder" else "A private download did not finish")
        j.state == Downloads.State.DONE && j.harmful -> cards.question("Careful with ${j.name}", j.verdict, buttons = listOf("Keep" to {}, "Delete" to { MainActivity.downloads!!.drop(j, true) }))
        j.state == Downloads.State.DONE -> say("${j.name} is in Downloads", "Open") { openDone(j) }
        j.state == Downloads.State.FAILED -> say("${j.name}: ${j.why.replaceFirstChar { it.lowercase() }}", "Show") { downloadsPage() }
    }
}

fun MainActivity.downloadSettings() = sheets.open("Downloads settings") {
    switch("Check for known harmful files", "The file’s fingerprint (SHA-256) is looked up in Team Cymru’s Malware Hash Registry, which knows what over 30 virus scanners found. Only the fingerprint is sent, encrypted, through Cloudflare. This finds known viruses, not new ones; Android gives no app a scanner of its own. Apps are also checked by Google Play Protect when you install them.", Prefs.checkFiles) { Prefs.checkFiles = it }
    switch("Save WebP and AVIF pictures as JPG", "They open everywhere then, or as PNG when they are see-through. Moving ones stay as they are.", Prefs.webpToJpg) { Prefs.webpToJpg = it }
    switch("Sort into folders", "Pictures, Videos, Music, Documents, Archives and Programs, each in a folder inside Downloads.", Prefs.sortDownloads) { Prefs.sortDownloads = it }
    switch("Only on Wi-Fi", "Downloads wait while you use mobile data.", Prefs.wifiOnly) { Prefs.wifiOnly = it; MainActivity.downloads!!.turn() }
    choice("Connections", "Files over 8 MB are fetched over several at once when the site allows it.", listOf("0" to "Automatic", "1" to "1", "2" to "2", "4" to "4", "8" to "8"), "${Prefs.connections}") { Prefs.connections = it.toInt() }
    choice("Speed limit", "For all downloads together.", listOf("0" to "None", "256" to "256 KB a second", "512" to "512 KB a second", "1024" to "1 MB a second", "2048" to "2 MB a second", "5120" to "5 MB a second", "10240" to "10 MB a second"), "${Prefs.speedLimit}") { Prefs.speedLimit = it.toInt() }
    choice("At the same time", "More than this wait for their turn.", listOf("0" to "All", "1" to "1 file", "2" to "2 files", "3" to "3 files", "5" to "5 files"), "${Prefs.atOnce}") { Prefs.atOnce = it.toInt(); MainActivity.downloads!!.turn() }
}

fun MainActivity.saveAs(name: String, type: String, write: (java.io.OutputStream) -> Unit) = MainActivity.downloads!!.keep(name, type, write) { j -> if (j == null) say("It could not be saved") else say("${j.name} is in Downloads", "Open") { openHere(j) } }
