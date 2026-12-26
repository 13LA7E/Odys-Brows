package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Paint
import android.text.format.DateUtils
import android.text.format.Formatter
import android.view.View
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
            val all = d.jobs.filter { typed.lowercase() in "${it.name} ${it.page}".lowercase() }
            for (j in all) {
                val kind = when { j.harmful -> Icon(context, Look.SHIELD, 20, Look.DANGER); j.type.startsWith("image/") -> Icon(context, Look.PICTURE, 20, Look.SOFT); else -> Icon(context, Look.SAVE, 20, Look.SOFT) }
                val go = when (j.state) {
                    Downloads.State.RUNNING, Downloads.State.WAITING -> button("Pause ${j.name}", Icon(context, "M9 6v12M15 6v12", 20, Look.SOFT)) { d.pause(j) }
                    Downloads.State.PAUSED, Downloads.State.FAILED -> button("Go on with ${j.name}", Icon(context, Look.RELOAD, 20, Look.ACCENT)) { d.resume(j) }
                    else -> null
                }?.apply { layoutParams = LinearLayout.LayoutParams(dp(48), dp(48)) }
                val r = list.row(j.name, note(j), kind, go, act = { if (j.state == Downloads.State.DONE) openDone(j) else held(j) }, hold = { held(j) })
                val col = r.getChildAt(1) as LinearLayout
                val note = col.getChildAt(1) as TextView
                if (j.harmful) note.setTextColor(Look.DANGER)
                if (j.state == Downloads.State.RUNNING || j.state == Downloads.State.PAUSED) { val l = Line(context); col.addView(l, LinearLayout.LayoutParams(-1, dp(10)).apply { topMargin = dp(2) }); if (j.size > 0) l.share = j.done / j.size.toFloat(); rows[j] = note to l }
            }
            if (all.isEmpty()) list.words(if (typed.isEmpty()) "Files you download are listed here." else "Nothing found.")
        }
        if (d.jobs.size > 5) field("", "Search downloads", "") { typed = it; fill() }
        list = part()
        fill()
        d.watcher = { fill() }
        post(object : Runnable { override fun run() { if (!isAttachedToWindow) return; for ((j, v) in rows) { v.first.text = note(j); if (j.size > 0) v.second.share = j.done / j.size.toFloat() }; postDelayed(this, 1000) } })
        group("More")
        link("From an address", "Type or paste where the file is.", Look.PLUS) {
            val f = cards.field("https://", ""); f.inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_URI
            cards.question("Download from an address", "", listOf(f), listOf("Cancel" to {}, "Download" to { val u = f.text.toString().trim().let { if (Address.isWeb(it)) it else "https://$it" }; if (Address.host(u).isEmpty()) say("That is not an address") else fetchFile(u, "") }))
        }
        link("Android’s Downloads folder", "", Look.SHARE) { start(Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS)) }
        link("Settings for downloads", "", Look.TUNE) { downloadSettings() }
        if (d.jobs.any { !it.running }) link("Clear the list", "The files stay.", Look.TRASH) { d.jobs.filter { it.state == Downloads.State.DONE || it.state == Downloads.State.FAILED }.forEach { d.drop(it, false) }; sheets.refresh() }
    }
}

/** Which of our own pages shows a file: "pdf", "pictures" or none. */
private fun page(j: Downloads.Job) = when (j.type) { "application/pdf" -> "pdf"; "image/jpeg", "image/png", "image/webp", "image/gif", "image/avif" -> "pictures"; else -> "" }
private fun MainActivity.openHere(j: Downloads.Job) { val f = j.file; if (f != null && page(j).isNotEmpty()) workPage(page(j), j.name to f) else openFile(j) }
private fun MainActivity.openDone(j: Downloads.Job) { if (j.harmful) cards.question("Open ${j.name}?", j.verdict, buttons = listOf("Open anyway" to { openHere(j) }, "Delete" to { MainActivity.downloads!!.drop(j, true); sheets.refresh() }, "Cancel" to {})) else openHere(j) }

private fun MainActivity.held(j: Downloads.Job) {
    val d = MainActivity.downloads!!
    val col = cards.column()
    col.addView(text(j.name, 15f, Look.TEXT, 500, oneLine = false).apply { setPadding(dp(18), dp(18), dp(18), dp(6)) })
    fun item(icon: String, name: String, act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name) { cards.close(true); act() })
    if (j.state == Downloads.State.DONE) {
        item(Look.UP, "Open") { openDone(j) }
        if (page(j).isNotEmpty() && !j.harmful) item(Look.SHARE, "Open with another app") { openFile(j) }
        j.file?.let { f -> item(Look.SHARE, "Share") { start(Intent.createChooser(Intent(Intent.ACTION_SEND).setType(j.type).putExtra(Intent.EXTRA_STREAM, f).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null)) } }
        if (j.hash.isNotEmpty()) item(Look.SHIELD, "Compare its SHA-256") {
            val f = cards.field("The one the site gives", "")
            cards.question("SHA-256", j.hash.chunked(8).joinToString(" "), listOf(f), listOf("Copy" to { copy(j.hash) }, "Compare" to { val a = f.text.filter { it.isLetterOrDigit() }.toString().lowercase(); if (a.isNotEmpty()) cards.question(if (a == j.hash) "They are the same" else "They are different", if (a == j.hash) "This is the file the site means." else "This is not the file that the site means, or it was damaged on its way.", buttons = listOf("OK" to {})) }))
        }
    } else if (j.running) item(Look.CLOSE, "Pause") { d.pause(j) } else item(Look.RELOAD, "Go on") { d.resume(j) }
    if (j.url.isNotEmpty()) item(Look.COPY, "Copy the address") { copy(j.url) }
    if (j.state == Downloads.State.DONE) item(Look.CLOSE, "Take off the list") { d.drop(j, false); if (sheets.isOpen) sheets.refresh() }
    item(Look.TRASH, if (j.state == Downloads.State.DONE) "Delete the file" else "Cancel the download") { d.drop(j, true); if (sheets.isOpen) sheets.refresh() }
    cards.open(col)
}

/** Fetches a file that no page is loading. */
fun MainActivity.fetchFile(url: String, page: String, ask: Boolean = true) {
    val private = tabs.active.private
    MainActivity.downloads!!.ask(url, page, private) { r -> if (r == null) say("Nothing could be fetched there") else offer(r, page, private, ask) }
}

/** The question before a download, after its address was looked up in the danger lists. */
fun MainActivity.offer(r: WebResponse, page: String, private: Boolean, ask: Boolean = true, end: String = "") {
    val d = MainActivity.downloads!!
    val j = d.describe(r, page, private, end)
    val no = { runCatching { r.body?.close() }; Unit }
    val from = Address.site(r.uri).ifEmpty { Address.site(page) }
    fun go() {
        say("Downloading ${j.name}", "Show") { downloadsPage() }
        d.start(r, j)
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
        cards.question("Download ${j.name}?", about, buttons = if (danger.isEmpty()) listOf("Cancel" to no, "Download" to ::go) else listOf("Download anyway" to ::go, "Cancel" to no), closed = no)
    }
    Engine.ask("danger", "url" to r.uri) { a -> question(a.optString("what")) }
    root.postDelayed({ question("") }, 1500) // the lists may still be on their way
}

/** Says what became of a download, wherever the owner is by then. */
fun MainActivity.downloaded(j: Downloads.Job) {
    if (isDestroyed) return
    when {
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
