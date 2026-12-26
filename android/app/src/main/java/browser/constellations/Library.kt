package browser.constellations

import android.net.Uri
import android.text.format.DateFormat
import android.view.View
import java.util.Calendar
import java.util.Date
import java.util.Locale

// History and bookmarks.

private fun dayName(ui: MainActivity, time: Long): String {
    fun day(t: Long) = Calendar.getInstance().apply { timeInMillis = t }.let { it.get(Calendar.YEAR) * 1000 + it.get(Calendar.DAY_OF_YEAR) }
    val now = System.currentTimeMillis()
    return when (day(time)) { day(now) -> "Today"; day(now - 86_400_000) -> "Yesterday"; else -> java.text.SimpleDateFormat(if (now - time < 300L * 86_400_000) "EEEE, d MMMM" else "d MMMM yyyy", Locale.ENGLISH).format(Date(time)) }
}
private fun dayStart(time: Long) = Calendar.getInstance().apply { timeInMillis = time; set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0) }

fun MainActivity.historyPage() = sheets.open("History") {
    val book = tabs.book
    lateinit var list: Sheet
    var typed = ""
    fun fill(before: Long) {
        val all = book.history(typed, before, 150)
        var day = if (before == Long.MAX_VALUE) "" else dayName(this@historyPage, before)
        for (v in all) {
            val d = dayName(this@historyPage, v.time)
            if (d != day) {
                day = d
                val from = dayStart(v.time)
                list.row(d, right = text("Forget", 13.5f, Look.ACCENT).apply { setPadding(dp(8), dp(12), dp(8), dp(12)); contentDescription = "Forget $d"; setOnClickListener { cards.question("Forget $d?", "All pages you visited then, from this phone’s history.", buttons = listOf("Cancel" to {}, "Forget" to { book.forgetSince(from.timeInMillis, from.apply { add(Calendar.DAY_OF_YEAR, 1) }.timeInMillis); book.later { post { sheets.refresh() } } })) } })
            }
            // The bright star is a page you came back to.
            list.row(v.title.ifBlank { Address.site(v.url) }, "${DateFormat.getTimeFormat(context).format(Date(v.time))}  ${Address.site(v.url)}", star(if (v.count > 1) 16 else 9, if (v.count > 1) Look.ACCENT else Look.NODE), act = { visit(v.url) }, hold = {
                val site = Address.site(v.url)
                cards.open(cards.column().apply {
                    addView(cards.item(Icon(context, Look.PLUS, 20, Look.SOFT), "Open") { cards.close(true); visit(v.url) })
                    addView(cards.item(Icon(context, Look.COPY, 20, Look.SOFT), "Copy the address") { cards.close(true); copy(v.url) })
                    addView(cards.item(Icon(context, Look.TRASH, 20, Look.SOFT), "Forget this visit") { cards.close(true); book.forget(v); book.later { post { sheets.refresh() } } })
                    addView(cards.item(Icon(context, Look.TRASH, 20, Look.SOFT), "Forget all of $site") { cards.close(true); cards.question("Forget $site?", "Its pages in the history, and its cookies and saved data: you will be signed out there.", buttons = listOf("Cancel" to {}, "Forget" to { forgetSite(site) })) })
                })
            })
        }
        if (all.isEmpty() && before == Long.MAX_VALUE) list.words(if (typed.isEmpty()) "Pages you visit are listed here. Private tabs never are." else "Nothing found.")
        if (all.size == 150) { lateinit var more: View; more = list.button("Older") { list.removeView(more); fill(all.last().time) } }
    }
    val soon = Runnable { list.removeAllViews(); fill(Long.MAX_VALUE) }
    field("", "Search your trail", "") { typed = it; removeCallbacks(soon); postDelayed(soon, 150) }
    list = part()
    fill(Long.MAX_VALUE)
}

fun MainActivity.forgetSite(site: String) {
    tabs.book.forgetSite(site)
    Engine.runtime.storageController.clearDataFromBaseDomain(site, Engine.SITE_DATA)
    tabs.closed.removeAll { Address.site(it.url).let { h -> h == site || h.endsWith(".$site") } }
    tabs.book.later { sheets.post { if (sheets.isOpen) sheets.refresh() } }
    say("$site is forgotten")
}

fun MainActivity.marksPage() = sheets.open("Bookmarks") {
    val book = tabs.book
    lateinit var list: Sheet
    fun fill(typed: String) {
        list.removeAllViews()
        val all = book.marks(typed)
        for ((folder, marks) in all.groupBy { it.folder }) {
            if (folder.isNotEmpty()) list.group(folder)
            for (m in marks) list.row(m.title, Address.site(m.url), Icon(context, Look.BOOK, 18, Look.MUTED), act = { visit(m.url) }, hold = {
                cards.open(cards.column().apply {
                    addView(cards.item(Icon(context, Look.PLUS, 20, Look.SOFT), "Open") { cards.close(true); visit(m.url) })
                    addView(cards.item(Icon(context, Look.TUNE, 20, Look.SOFT), "Change") { cards.close(true); editMark(m) })
                    addView(cards.item(Icon(context, Look.SHARE, 20, Look.SOFT), "Share") { cards.close(true); share(m.url, m.title) })
                    addView(cards.item(Icon(context, Look.TRASH, 20, Look.SOFT), "Delete") { cards.close(true); book.unmark(m); sheets.refresh(); say("Deleted", "Undo") { book.mark(m.url, m.title, m.folder); if (sheets.top == "Bookmarks") sheets.refresh() } })
                })
            })
        }
        if (all.isEmpty()) list.words(if (typed.isEmpty()) "Add a page from its menu, or bring your bookmarks along from another browser." else "Nothing found.")
    }
    field("", "Search bookmarks", "") { fill(it) }
    list = part()
    fill("")
    group("Take along")
    link("Import", "The bookmarks file that any browser saves (HTML).", Look.SAVE) {
        pickFiles(arrayOf("text/html", "application/xhtml+xml", "text/plain"), false) { f -> f.firstOrNull()?.let { uri ->
            val html = readText(uri, 20_000_000)
            if (html == null) say("That file can’t be read") else { val n = book.importMarks(html); sheets.refresh(); say(if (n == 0) "No new bookmarks in that file" else if (n == 1) "1 bookmark added" else "$n bookmarks added") }
        } }
    }
    link("Export", "Saves them as a file that other browsers read.", Look.SHARE) { saveAs("bookmarks.html", "text/html") { it.write(book.marksFile().toByteArray()) } }
}

fun MainActivity.editMark(m: Mark) {
    val name = cards.field("Name", m.title); val url = cards.field("Address", m.url); val folder = cards.field("Folder", m.folder)
    cards.question("Bookmark", "", listOf(name, url, folder), listOf("Delete" to { tabs.book.unmark(m); if (sheets.isOpen) sheets.refresh() }, "Save" to {
        if (Address.isWeb(url.text.toString().trim())) { tabs.book.change(m, name.text.toString().trim().ifEmpty { m.title }, url.text.toString().trim(), folder.text.toString().trim().take(60)); if (sheets.isOpen) sheets.refresh() } else say("The address has to start with https://")
    }))
}

/** A file the owner picked, as text; null when it cannot be read or is larger than `most` bytes. */
fun MainActivity.readText(uri: Uri, most: Int): String? = runCatching {
    contentResolver.openInputStream(uri)?.use { s -> val b = s.readNBytesUpTo(most + 1); if (b.size > most) null else String(b, Charsets.UTF_8) }
}.getOrNull()

fun java.io.InputStream.readNBytesUpTo(most: Int): ByteArray {
    val out = java.io.ByteArrayOutputStream()
    val part = ByteArray(1 shl 16)
    while (out.size() < most) { val n = read(part, 0, minOf(part.size, most - out.size())); if (n < 0) break; out.write(part, 0, n) }
    return out.toByteArray()
}
