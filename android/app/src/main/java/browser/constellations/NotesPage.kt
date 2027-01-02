package browser.constellations

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.view.Gravity
import android.view.View
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import org.mozilla.geckoview.GeckoSession

// Notes (H8): the list as a small trail, and the sheet to write on.

private const val SHEET = "Note"
private const val TRASH = "\u0000trash"
const val NOTES = "Notes"

/** What the page shows now; kept while the app runs, so that Back finds it as it was. */
private object Desk {
    var folder = ""
    var query = ""
    /** Writes down what is being written at once. */
    var flush: () -> Unit = {}
    /** Somebody in a private tab has said yes to writing. */
    var allowed = false
    val pictures = android.util.LruCache<String, Bitmap>(12)
}
fun flushNotes() = Desk.flush()

/** A note on the trail: its star or its dot, and the line that goes on to its neighbours. */
class Bead(private val v: View, private val star: Boolean, private val first: Boolean, private val last: Boolean, private val at: Float = 28f) : android.graphics.drawable.Drawable() {
    private val p = Paint(Paint.ANTI_ALIAS_FLAG)
    private val sign = if (star) v.context.star(16) else null
    override fun draw(c: Canvas) {
        val x = v.dp(34f); val y = v.dp(at); val gap = v.dp(if (star) 12f else 7f)
        p.color = Look.HAIR; p.strokeWidth = v.dp(1.2f)
        if (!first) c.drawLine(x, 0f, x, y - gap, p)
        if (!last) c.drawLine(x, y + gap, x, bounds.bottom.toFloat(), p)
        if (sign != null) { val h = v.dp(8); sign.setBounds(x.toInt() - h, y.toInt() - h, x.toInt() + h, y.toInt() + h); sign.draw(c) } else { p.color = Look.MUTED; c.drawCircle(x, y, v.dp(3f), p) }
    }
    override fun setAlpha(a: Int) = Unit
    override fun setColorFilter(f: android.graphics.ColorFilter?) = Unit
    @Deprecated("Deprecated in Java") override fun getOpacity() = android.graphics.PixelFormat.TRANSLUCENT
}

private fun MainActivity.notes() = Notes.of(this)
/** (Not `again`: the window has one of its own, and that would win.) */
private fun MainActivity.relist() { if (sheets.top == NOTES) sheets.refresh() }
private fun MainActivity.mayWrite() = !tabs.active.private || Desk.allowed

/** In a private tab nothing is written without a yes. */
private fun MainActivity.asked(then: () -> Unit) {
    if (mayWrite()) return then()
    cards.question("Write in a private tab?", "Notes are kept on this phone, also after your private tabs are closed.", buttons = listOf("Cancel" to {}, "Write here anyway" to { Desk.allowed = true; then() }))
}

fun MainActivity.notesPage() = sheets.open(NOTES, { Desk.query = ""; Desk.allowed = false }) {
    val all = notes()
    lateinit var list: Sheet
    val chips = LinearLayout(context).apply { setPadding(dp(24), 0, dp(16), 0) }
    button("New note", true) { asked { newNote() } }
    fun fill() {
        list.removeAllViews(); chips.removeAllViews()
        val there = all.all.values.filter { it.trashed == 0L }; val gone = all.all.values.filter { it.trashed > 0 }
        val folders = there.map { it.folder }.filter { it.isNotEmpty() }.distinct().sortedWith(String.CASE_INSENSITIVE_ORDER)
        if (Desk.folder == TRASH && gone.isEmpty() || Desk.folder.isNotEmpty() && Desk.folder != TRASH && Desk.folder !in folders) Desk.folder = ""
        fun chip(name: String, key: String) = chips.addView(text(name, 13.5f, if (key == Desk.folder) Look.ACCENT else Look.SOFT, if (key == Desk.folder) 500 else 400).apply {
            gravity = Gravity.CENTER; maxWidth = dp(200); setPadding(dp(14), 0, dp(14), 0); background = press(round(if (key == Desk.folder) Look.accent(0x24) else 0x12FFFFFF, dp(18f)), dp(18f))
            contentDescription = if (key == Desk.folder) "$name, chosen" else name; isSelected = key == Desk.folder; setOnClickListener { Desk.folder = key; fill() }
            if (key.isNotEmpty() && key != TRASH) setOnLongClickListener { folderCard(key); true }
        }, LinearLayout.LayoutParams(-2, dp(48)).apply { marginEnd = dp(8) })
        if (folders.isNotEmpty() || gone.isNotEmpty()) { chip("All", ""); folders.forEach { chip(it, it) }; if (gone.isNotEmpty()) chip("Trash", TRASH) }
        (chips.parent as View).visibility = if (chips.childCount > 0) View.VISIBLE else View.GONE
        val typed = Desk.query.trim().lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
        val trash = Desk.folder == TRASH
        val shown = (if (trash) gone.sortedByDescending { it.trashed } else there.filter { Desk.folder.isEmpty() || it.folder == Desk.folder }.sortedWith(compareByDescending<Note> { it.pinned }.thenByDescending { it.changed }))
            .filter { n -> typed.isEmpty() || (n.text + "\n" + n.folder).lowercase().let { t -> typed.all { it in t } } }
        if (trash) { list.words("Notes stay here for ${Notes.TRASH_DAYS} days."); if (mayWrite()) list.button("Empty the trash") { cards.question("Delete ${gone.size} ${if (gone.size == 1) "note" else "notes"} for good?", "", buttons = listOf("Cancel" to {}, "Delete" to { all.delete(gone); Desk.folder = ""; relist() })) } }
        shown.take(300).forEachIndexed { i, n ->
            val rest = Notes.rest(n.text)
            val note = listOf(whenWas(n.changed), if (Desk.folder.isEmpty()) n.folder else "", rest).filter { it.isNotEmpty() }.joinToString("  ")
            val r = list.row(Notes.title(n.text), note, act = { if (trash) goneCard(n) else notePage(n.id) }, hold = { if (trash) goneCard(n) else noteCard(n) })
            r.setPadding(dp(60), dp(16), dp(24), dp(12)); r.gravity = Gravity.TOP
            ((r.getChildAt(0) as LinearLayout).getChildAt(1) as? android.widget.TextView)?.apply { maxLines = 2; ellipsize = android.text.TextUtils.TruncateAt.END }
            r.background = press(Bead(r, n.pinned && !trash, i == 0, i == shown.size - 1 || i == 299), 0f)
            if (n.pinned) r.contentDescription = "Pinned, ${r.contentDescription}"
        }
        if (shown.size > 300) list.words("${shown.size - 300} more. Search for them above.")
        if (shown.isEmpty()) list.words(if (!all.loaded) "" else if (typed.isNotEmpty()) "Nothing found." else "Write something down, tick off a list, or keep a page or a quotation from its menu. Notes stay on this phone.")
    }
    field("", "Search notes", Desk.query) { Desk.query = it; fill() }
    addView(HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false; addView(chips) })
    list = part()
    if (tabs.active.private && !Desk.allowed) words("You are in a private tab: you can read your notes here, and are asked before anything is written.", 13f)
    if (all.loaded && all.all.values.any { it.trashed == 0L }) { group("Take along"); link("Export all notes", "One archive with a Markdown file for each, and the pictures.", Look.SHARE) { export(all.all.values.filter { it.trashed == 0L }, "Notes.zip") } }
    if (all.loaded) fill() else all.load { relist() }
}

fun whenWas(ms: Long): String {
    val day = java.time.Instant.ofEpochMilli(ms).atZone(java.time.ZoneId.systemDefault()); val now = java.time.ZonedDateTime.now()
    return when { day.toLocalDate() == now.toLocalDate() -> day.format(java.time.format.DateTimeFormatter.ofPattern("HH:mm")); day.toLocalDate() == now.toLocalDate().minusDays(1) -> "Yesterday"
        else -> day.format(java.time.format.DateTimeFormatter.ofPattern(if (day.year == now.year) "d MMM" else "d MMM yyyy", java.util.Locale.ENGLISH)) }
}

private fun MainActivity.newNote() { val now = System.currentTimeMillis(); notePage(Notes.newId(), Note("", folder = Desk.folder.takeIf { it != TRASH } ?: "", made = now, changed = now)) }

private fun MainActivity.export(some: List<Note>, name: String) {
    Desk.flush()
    val all = notes(); val one = some.singleOrNull()
    if (one != null && Notes.pictures(one.text).isEmpty()) saveAs("${Notes.fileName(Notes.title(one.text))}.md", "text/markdown") { it.write(one.text.toByteArray()) }
    else { val copy = some.map { Note(it.id, it.text, it.folder) }; saveAs(name, "application/zip") { all.export(copy, it) } }
}

private fun MainActivity.change(n: Note, does: Note.() -> Unit) { n.does(); notes().save(n) { if (!it) say("It could not be saved") }; relist() }
private fun MainActivity.throwAway(n: Note) = asked {
    change(n) { trashed = System.currentTimeMillis() }
    say("In the trash", "Undo") { change(n) { trashed = 0 } }
}

/** What can be done with a note. */
private fun MainActivity.noteCard(n: Note, open: Boolean = false) {
    val col = cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
    fun item(icon: String, name: String, note: String = "", act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name, note) { cards.close(true); act() })
    if (!open) item(Look.PAGE, "Open") { notePage(n.id) }
    item(Look.PIN, if (n.pinned) "Unpin" else "Pin to the top") { asked { change(n) { pinned = !pinned } } }
    item(Look.BOOK, "Folder", n.folder.ifEmpty { "None" }) { asked { folderOf(n) } }
    item(Look.SHARE, "Share as text") { Desk.flush(); share(n.text.replace(Regex("!\\[[^]]*]\\(note:[^)]*\\)\\n?"), ""), Notes.title(n.text)) }
    item(Look.SAVE, "Save as a file", "Markdown") { export(listOf(n), "${Notes.fileName(Notes.title(n.text))}.zip") }
    item(Look.TRASH, "Move to the trash") { asked { if (open) { Desk.flush(); sheets.back() }; throwAway(n) } }
    cards.open(col)
}
private fun MainActivity.goneCard(n: Note) = cards.question(Notes.title(n.text), Notes.rest(n.text), buttons = listOf("Delete for good" to { asked { notes().delete(listOf(n)); relist() } }, "Put back" to { asked { change(n) { trashed = 0 } } }))

private fun MainActivity.folderOf(n: Note) {
    val folders = notes().all.values.filter { it.trashed == 0L }.map { it.folder }.filter { it.isNotEmpty() }.distinct().sortedWith(String.CASE_INSENSITIVE_ORDER)
    fun fresh() { val f = cards.field("Name of the folder"); cards.question("New folder", "", listOf(f), listOf("Cancel" to {}, "Move there" to { val w = f.text.toString().trim().take(60); if (w.isNotEmpty()) change(n) { folder = w } })) }
    if (folders.isEmpty()) return fresh()
    choose("Folder", listOf("" to "None") + folders.map { it to it } + (TRASH to "New folder…"), n.folder) { if (it == TRASH) fresh() else change(n) { folder = it } }
}
private fun MainActivity.folderCard(name: String) = asked {
    val f = cards.field("Name", name)
    fun to(now: String) { Desk.folder = now; for (n in notes().all.values.filter { it.folder == name }) { n.folder = now; notes().save(n) }; relist() }
    cards.question("Folder", "Its notes stay when the folder goes.", listOf(f), listOf("Remove" to { to("") }, "Rename" to { f.text.toString().trim().take(60).takeIf { it.isNotEmpty() }?.let(::to) }))
}

fun MainActivity.notePage(id: String, fresh: Note? = null) {
    val all = notes()
    if (!all.loaded) return all.load { notePage(id) }
    val n = all.all[id] ?: fresh?.let { Note(id, folder = it.folder, made = it.made, changed = it.changed) } ?: return
    var pen: Pen? = null
    val beat = Runnable { Desk.flush() }
    sheets.open(SHEET, { Desk.flush(); Desk.flush = {}; root.removeCallbacks(beat); if (n.text.isBlank()) all.delete(listOf(n)) }) {
        val p = pen
        val line = LinearLayout(context).apply { gravity = Gravity.CENTER_VERTICAL }
        val state = text("", 13f, Look.MUTED).apply { accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_NONE }
        lateinit var undo: View; lateinit var redo: View
        fun put(name: String, icon: String, act: () -> Unit) = button(name, Icon(context, icon, 20, Look.SOFT), act).also { line.addView(it, dp(48), dp(48)) }
        fun looks() { val e = p ?: pen; for ((b, on) in listOf(undo to (e?.canUndo == true), redo to (e?.canRedo == true))) { b.isEnabled = on; b.alpha = if (on) 1f else .35f } }
        val name = getChildAt(1); removeAllViews(); name.contentDescription = Notes.title(n.text)
        put("Back", Look.BACK) { sheets.back() }
        line.addView(state, LinearLayout.LayoutParams(0, -2, 1f).apply { marginStart = dp(8) })
        undo = put("Undo", Look.UNDO) { pen?.undo() }; redo = put("Redo", Look.REDO) { pen?.redo() }
        put("More for this note", Look.MORE) { Desk.flush(); noteCard(n, true) }
        addView(line, LinearLayout.LayoutParams(-1, dp(48)).apply { marginStart = dp(8); marginEnd = dp(8); topMargin = dp(8) })
        var ready = false
        fun picture(x: String): Bitmap? = Desk.pictures[x] ?: run {
            Net.aside({ android.graphics.BitmapFactory.decodeFile(all.file(x)!!.path)!! }) { r -> r.getOrNull()?.let { Desk.pictures.put(x, it); pen?.again() } }; null }
        // The same one after another page has lain over it: the caret and the steps of undo are still there.
        val e = p?.also { (it.parent as? android.view.ViewGroup)?.removeView(it) } ?: Pen(context, { x -> picture(x) }, { u -> visit(u) }).also { pen = it }
        e.hint = "Write here"; e.contentDescription = null
        e.setPadding(dp(24), dp(12), dp(24), dp(96))
        e.changed = {
            if (ready) {
                n.text = e.text.toString(); n.changed = System.currentTimeMillis(); looks()
                state.text = if (n.text.length > Notes.MOST) "Too long to be saved" else "Writing…"
                root.removeCallbacks(beat); root.postDelayed(beat, 600)
                Desk.flush = { root.removeCallbacks(beat); Desk.flush = {}; if (n.text.isNotBlank()) all.save(n) { good -> state.text = if (good) "Saved" else if (n.text.length > Notes.MOST) "Too long to be saved" else "Not saved. Is there room on the phone?" } }
            }
        }
        if (p == null) e.show(n.text)
        ready = true; looks()
        e.locked = !mayWrite()
        if (tabs.active.private) e.imeOptions = e.imeOptions or android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
        // Pictures pasted, dropped or sent by the keyboard.
        androidx.core.view.ViewCompat.setOnReceiveContentListener(e, arrayOf("image/*")) { _, got ->
            val parts = got.partition { it.uri != null }
            parts.first?.clip?.let { c -> for (i in 0 until c.itemCount) c.getItemAt(i).uri?.let { addPicture(e, it) } }
            parts.second
        }
        if (n.trashed > 0) e.locked = true
        addView(e, LinearLayout.LayoutParams(-1, -2, 1f))
        if (!mayWrite()) { foot(text("Write here anyway", 14f, Look.ACCENT, 500).apply { gravity = Gravity.CENTER; minHeight = dp(52); background = press(null, 0f); contentDescription = "You are in a private tab. Write here anyway"; setOnClickListener { asked { sheets.refresh(); pen?.requestFocus() } } }); return@open }
        val tools = LinearLayout(context).apply { setPadding(dp(8), 0, dp(8), 0) }
        fun tool(name: String, icon: String, act: () -> Unit) = tools.addView(button(name, Icon(context, icon, 20, Look.SOFT), act), dp(52), dp(52))
        tool("Checklist", Look.CHECK) { e.lines("- [ ] ") }
        tool("List", Look.LIST) { e.lines("- ") }
        tool("Heading", Look.HEAD) { e.lines("# ") }
        tool("Bold", Look.BOLD) { e.wrap("**") }
        tool("Italic", Look.SLANT) { e.wrap("*") }
        tool("Quotation", Look.QUOTE) { e.lines("> ") }
        tool("Link", Look.LINK) { linkCard(e) }
        tool("Picture", Look.PICTURE) { pickFiles(arrayOf("image/*"), true) { f -> f.take(20).forEach { addPicture(e, it) } } }
        foot(HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false; isFillViewport = true; addView(tools) })
        if (n.text.isEmpty()) e.post { e.requestFocus(); getSystemService(android.view.inputmethod.InputMethodManager::class.java).showSoftInput(e, 0) }
    }
}

private fun MainActivity.addPicture(e: Pen, from: android.net.Uri) = notes().add({ contentResolver.openInputStream(from) }) { x -> if (x == null) say("That picture can’t be read") else e.addLine("![](note:$x)") }

private fun MainActivity.linkCard(e: Pen) {
    val there = e.linkHere()
    if (there != null) return cards.question("Link", there, buttons = listOf("Copy" to { copy(there) }, "Open" to { visit(there) }))
    val url = cards.field("Address", tabs.active.url.takeIf { Address.isWeb(it) && !tabs.active.private } ?: ""); val words = cards.field("Words", e.chosen.replace('\n', ' '))
    cards.question("Put in a link", "", listOf(url, words), listOf("Cancel" to {}, "Put in" to { val u = Address.of(url.text.toString().trim()); if (u == null) say("The address has to begin with http:// or https://") else e.putLink(words.text.toString().trim(), u) }))
}

/** Keeps a page, or words chosen on it, with the link to it. */
fun MainActivity.keepInNotes(tab: Tab, words: String) {
    val does = {
        val now = System.currentTimeMillis()
        val n = Note(Notes.newId(), Notes.fromPage(words, tab.title.ifBlank { Address.site(tab.url) }, tab.url).take(Notes.MOST), made = now, changed = now)
        notes().load { notes().save(n) { good -> if (good) say("In your notes", "Open") { notesPage(); notePage(n.id) } else say("It could not be saved") } }
    }
    // Each time: what is read in a private tab is not kept by a yes from before.
    if (tab.private) cards.question("Keep this in your notes?", "You are in a private tab. The note and its link stay on this phone after the tab is closed.", buttons = listOf("Cancel" to {}, "Keep it" to does)) else does()
}

/** The menu over chosen words of a page, with one thing more. */
class Chosen(private val ui: MainActivity, private val tab: Tab) : org.mozilla.geckoview.BasicSelectionActionDelegate(ui) {
    override fun getAllActions() = super.getAllActions() + KEEP
    override fun isActionAvailable(id: String) = if (id == KEEP) selection?.let { it.flags and GeckoSession.SelectionActionDelegate.FLAG_IS_COLLAPSED == 0 && it.text.isNotBlank() && Address.isWeb(tab.url) } == true else super.isActionAvailable(id)
    override fun prepareAction(id: String, item: android.view.MenuItem) { if (id == KEEP) item.title = "Save to Notes" else super.prepareAction(id, item) }
    override fun performAction(id: String, item: android.view.MenuItem): Boolean {
        if (id != KEEP) return super.performAction(id, item)
        val words = selection?.text ?: return false
        clearSelection(); ui.keepInNotes(tab, words)
        return true
    }
    private companion object { const val KEEP = "browser.constellations.KEEP" }
}
