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
            if (seen.isNotEmpty()) { list.group("Latest"); list.views("Latest", ::fill); list.files(seen.take(8), seen, "Latest", ::fill); if (seen.size > 8) list.link("All ${seen.size} files") { filesPage("") } }
            if (d.jobs.none { !it.locked }) list.words("Files you download are listed here.")
            else if (seen.isNotEmpty()) list.words("${seen.size} ${if (seen.size == 1) "file" else "files"}, ${size(seen.sumOf { it.size.coerceAtLeast(0) })}. ${size(android.os.StatFs(android.os.Environment.getDataDirectory().path).availableBytes)} free on the phone.", 13f)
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
            if (all.isNotEmpty()) list.views(kind, ::fill)
            list.files(all, all, kind, ::fill)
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
            if (all.isNotEmpty()) list.views(SAFE, ::fill)
            if (gridOf(SAFE)) list.files(all, all, SAFE, ::fill) else {
                all.filter { group(it) == "Pictures" }.let { if (it.isNotEmpty()) { list.grid(it, it, 3, false); list.addView(View(context), LinearLayout.LayoutParams(1, dp(10))) } }
                list.files(all.filter { group(it) != "Pictures" }, all, SAFE, ::fill)
            }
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
private fun Sheet.file(j: Downloads.Job, all: List<Downloads.Job>, wide: Int = 112) {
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
        if (j.seen > 0 && j.length > 0) box.addView(View(context).apply { setBackgroundColor(Look.ACCENT) }, FrameLayout.LayoutParams((dp(wide) * j.seen / j.length).toInt(), dp(2), Gravity.BOTTOM))
    }
    r.addView(box, LinearLayout.LayoutParams(dp(if (film) wide else wide * 3 / 7), dp(if (film) wide * 4 / 7 else wide * 3 / 7)).apply { marginEnd = dp(14) })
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
    Thumbs.put(picture, j, if (wide > 150) 640 else 384) { if (film && j.length > 0) { long.text = clock(j.length); long.visibility = View.VISIBLE } }
}

// --- How files are shown: as a list or side by side, and how large. Each page keeps its own way. ---

private fun gridOf(place: String) = Prefs.note("view $place").ifEmpty { if (place == "Pictures") "Grid" else "List" } == "Grid"
private const val SIZES = 4
private fun sizeOf(place: String) = Prefs.note("size $place").toIntOrNull()?.coerceIn(0, SIZES - 1) ?: 1

/** The buttons for it. */
private fun Sheet.views(place: String, again: () -> Unit) {
    val grid = gridOf(place); val now = sizeOf(place)
    fun resize(by: Int) { val to = (sizeOf(place) + by).coerceIn(0, SIZES - 1); if (to != sizeOf(place)) { Prefs.note("size $place", "$to"); performHapticFeedback(android.view.HapticFeedbackConstants.CLOCK_TICK); again() } }
    val row = LinearLayout(context).apply { gravity = Gravity.CENTER_VERTICAL; setPadding(dp(12), 0, dp(12), dp(4)) }
    fun put(name: String, path: String, on: Boolean, can: Boolean = true, act: () -> Unit) = row.addView(context.button(name, Icon(context, path, 20, if (on) Look.ACCENT else if (can) Look.SOFT else Look.MUTED), act).apply { isSelected = on; if (!can) { alpha = .4f; isEnabled = false } }, dp(48), dp(48))
    put("As a list", Look.LIST, !grid) { Prefs.note("view $place", "List"); again() }
    put("Side by side", Look.GRID, grid) { Prefs.note("view $place", "Grid"); again() }
    row.addView(View(context), LinearLayout.LayoutParams(0, 1, 1f))
    put("Smaller pictures", Look.MINUS, false, now > 0) { resize(-1) }
    put("Larger pictures", Look.PLUS, false, now < SIZES - 1) { resize(1) }
    addView(row)
    // Heard by the whole page: the list itself ends below its last file.
    var page = this; while (page.parent is Sheet) page = page.parent as Sheet
    page.pinched = ::resize
}

/** `of` as this page shows them, some at a time: hundreds of pictures at once would be slow and take much memory. */
private fun Sheet.files(of: List<Downloads.Job>, all: List<Downloads.Job>, place: String, again: () -> Unit, from: Int = 0) {
    val some = of.subList(from, minOf(of.size, from + 60))
    val large = sizeOf(place)
    if (gridOf(place)) grid(some, all, (if (resources.configuration.screenWidthDp > 600) intArrayOf(7, 5, 4, 3) else intArrayOf(4, 3, 2, 1))[large], place != "Pictures")
    else for (j in some) file(j, all, intArrayOf(80, 112, 148, 188)[large])
    val left = of.size - from - some.size
    if (left > 0) { lateinit var more: View; more = link("Show more", "$left more files") { removeView(more); files(of, all, place, again, from + 60) } }
}

/** Side by side. */
private fun Sheet.grid(some: List<Downloads.Job>, all: List<Downloads.Job>, across: Int, named: Boolean) {
    val ui = context as MainActivity
    // Films alone are shown in their own shape, a mixed page in squares.
    val films = some.all { group(it) == "Videos" }
    val gap = if (named) 5 else 2
    for (few in some.chunked(across)) {
        val line = LinearLayout(context).apply { setPadding(dp(24 - gap), 0, dp(24 - gap), 0) }
        for (i in 0 until across) {
            val j = few.getOrNull(i)
            val cell = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
            line.addView(cell, LinearLayout.LayoutParams(0, -2, 1f).apply { setMargins(dp(gap), dp(gap), dp(gap), dp(gap)) })
            if (j == null) continue
            val box = object : FrameLayout(context) { override fun onMeasure(w: Int, h: Int) = super.onMeasure(w, MeasureSpec.makeMeasureSpec(MeasureSpec.getSize(w).let { if (films) it * 9 / 16 else if (across == 1) it * 3 / 4 else it }, MeasureSpec.EXACTLY)) }
            box.background = round(Look.SURFACE, dp(if (across < 3) 14f else 10f)); box.clipToOutline = true
            val v = ImageView(context).apply { scaleType = ImageView.ScaleType.CENTER; setImageDrawable(if (j.harmful) Icon(context, Look.SHIELD, 20, Look.DANGER) else Icon(context, sign(group(j)), 20, Look.SOFT)) }
            box.addView(v, FrameLayout.LayoutParams(-1, -1))
            val long = context.text("", 11.5f, Look.STRONG, 500).apply { background = round(0xB3000000.toInt(), dp(6f)); setPadding(dp(5), dp(3), dp(5), dp(3)); visibility = View.GONE; fontFeatureSettings = "tnum" }
            val film = group(j) == "Videos"
            if (film) {
                box.addView(long, FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.END).apply { setMargins(0, 0, dp(6), dp(6)) })
                if (j.seen > 0 && j.length > 0) box.addView(Line(context).apply { share = j.seen / j.length.toFloat() }, FrameLayout.LayoutParams(-1, dp(4), Gravity.BOTTOM))
            }
            cell.addView(box, LinearLayout.LayoutParams(-1, -2))
            if (named) cell.addView(context.text(j.name, if (across == 1) 15f else 12.5f, Look.TEXT).apply { setPadding(dp(2), dp(7), dp(2), dp(if (across == 1) 2 else 6)) })
            if (named && across == 1) cell.addView(context.text(ui.note(j).substringBefore('\n'), 12.5f, if (j.harmful) Look.DANGER else Look.MUTED).apply { setPadding(dp(2), dp(2), dp(2), dp(10)) })
            cell.foreground = context.press(null, dp(12f))
            cell.contentDescription = if (j.harmful) "${j.name}, ${j.verdict}" else j.name
            cell.setOnClickListener { ui.openDone(j, all) }
            cell.setOnLongClickListener { ui.held(j); true }
            Thumbs.put(v, j, if (across == 1) 720 else 384) { if (film && j.length > 0) { long.text = clock(j.length); long.visibility = View.VISIBLE } }
        }
        addView(line)
    }
}

/** A look into a file without opening it: a film runs without sound, and a finger drawn across it goes through it. */
@SuppressLint("ViewConstructor")
private class Peek(private val ui: MainActivity, private val j: Downloads.Job, private val open: () -> Unit) : FrameLayout(ui) {
    private val still = ImageView(ui).apply { scaleType = ImageView.ScaleType.FIT_CENTER }
    private val film = group(j) == "Videos"
    private var player: android.media.MediaPlayer? = null
    private var ready = false
    private val line = Line(ui)
    private var shape = 16 / 9f
    private var x0 = 0f; private var y0 = 0f; private var slides = false
    private val picture = android.view.TextureView(ui)
    private val tick = object : Runnable { override fun run() { val p = player ?: return; if (ready && !slides && p.duration > 0) line.share = p.currentPosition / p.duration.toFloat(); postDelayed(this, 100) } }

    init {
        setBackgroundColor(0xFF000000.toInt())
        if (film) addView(picture, LayoutParams(-1, -1, Gravity.CENTER))
        addView(still, LayoutParams(-1, -1))
        Thumbs.put(still, j, 720) { still.scaleType = ImageView.ScaleType.FIT_CENTER; still.drawable?.let { if (it.intrinsicHeight > 0 && it !is Icon) form(it.intrinsicWidth / it.intrinsicHeight.toFloat()) } }
        if (film) addView(line, LayoutParams(-1, dp(10), Gravity.BOTTOM).apply { setMargins(dp(14), 0, dp(14), dp(4)) })
        contentDescription = if (film) "Preview of ${j.name}. Slide across it to look through it" else "Preview of ${j.name}"
        picture.surfaceTextureListener = object : android.view.TextureView.SurfaceTextureListener {
            override fun onSurfaceTextureAvailable(s: android.graphics.SurfaceTexture, w: Int, h: Int) = begin(s)
            override fun onSurfaceTextureSizeChanged(s: android.graphics.SurfaceTexture, w: Int, h: Int) = Unit
            override fun onSurfaceTextureDestroyed(s: android.graphics.SurfaceTexture): Boolean { end(); return true }
            override fun onSurfaceTextureUpdated(s: android.graphics.SurfaceTexture) { if (ready && still.visibility == VISIBLE) still.visibility = INVISIBLE }
        }
    }
    private fun form(s: Float) { if (s > 0 && kotlin.math.abs(s - shape) > .01f) { shape = s; requestLayout() } }
    override fun onMeasure(w: Int, h: Int) {
        val wide = MeasureSpec.getSize(w); val high = minOf((wide / shape).toInt(), dp(if (resources.configuration.screenHeightDp < 480) 150 else 320))
        super.onMeasure(w, MeasureSpec.makeMeasureSpec(high, MeasureSpec.EXACTLY))
        picture.measure(MeasureSpec.makeMeasureSpec(minOf(wide, (high * shape).toInt()), MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(high, MeasureSpec.EXACTLY))
    }
    private fun begin(s: android.graphics.SurfaceTexture) {
        if (player != null || !isShown) return
        val p = android.media.MediaPlayer()
        player = p
        runCatching {
            p.setDataSource(ui, j.file!!)
            p.setSurface(android.view.Surface(s))
            p.setVolume(0f, 0f); p.isLooping = true
            p.setOnVideoSizeChangedListener { _, w, h -> if (w > 0 && h > 0) form(w / h.toFloat()) }
            p.setOnErrorListener { _, _, _ -> end(); true }
            p.setOnPreparedListener { if (player === p) { if (p.duration > 60_000) p.seekTo(p.duration / 10L, android.media.MediaPlayer.SEEK_CLOSEST_SYNC); p.start(); ready = true; tick.run() } }
            p.prepareAsync()
        }.onFailure { end() }
    }
    private fun end() { ready = false; removeCallbacks(tick); player?.let { p -> player = null; runCatching { p.release() } }; still.visibility = VISIBLE }
    override fun onVisibilityAggregated(shown: Boolean) { super.onVisibilityAggregated(shown); if (!shown) end() }
    override fun onDetachedFromWindow() { end(); super.onDetachedFromWindow() }

    @SuppressLint("ClickableViewAccessibility") // a tap ends in performClick
    override fun onTouchEvent(e: android.view.MotionEvent): Boolean {
        when (e.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN -> { x0 = e.x; y0 = e.y; slides = false }
            android.view.MotionEvent.ACTION_MOVE -> {
                val p = player
                if (!slides && ready && kotlin.math.abs(e.x - x0) > dp(8) && kotlin.math.abs(e.x - x0) > kotlin.math.abs(e.y - y0)) { slides = true; parent.requestDisallowInterceptTouchEvent(true); p?.pause() }
                if (slides && p != null && p.duration > 0) { val s = ((e.x - dp(14)) / (width - dp(28))).coerceIn(0f, 1f); line.share = s; p.seekTo((p.duration * s).toLong(), android.media.MediaPlayer.SEEK_CLOSEST_SYNC) }
            }
            android.view.MotionEvent.ACTION_UP -> if (slides) { slides = false; player?.start() } else if (kotlin.math.hypot(e.x - x0, e.y - y0) < dp(12)) performClick()
            android.view.MotionEvent.ACTION_CANCEL -> if (slides) { slides = false; player?.start() }
        }
        return true
    }
    override fun performClick(): Boolean { super.performClick(); open(); return true }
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
    if (j.state == Downloads.State.DONE && j.file != null && !j.harmful && group(j) in setOf("Videos", "Pictures")) col.addView(Peek(this, j) { cards.close(true); openDone(j) })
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

/** What the page in front plays, as files: first the film it is about (`film.js`), or the video that was `held`, and only then, if wanted, what else was loaded. */
fun MainActivity.films(t: Tab, held: Boolean = false, called: String = "") = Engine.ask("films", "held" to held, wait = 5000) { a ->
    class Loaded(val url: String, val list: Boolean, val size: Long)
    fun part(name: String) = a.optJSONArray(name)?.let { l -> (0 until minOf(l.length(), 40)).mapNotNull(l::optJSONObject) }.orEmpty().map { Loaded(it.optString("url"), it.optString("kind") == "list", it.optLong("size")) }.filter { Address.isWeb(it.url) }.distinctBy { it.url }
    val mine = part("mine"); val rest = part("rest")
    val title = called.ifBlank { if (held || t.film == null) "" else t.track }.ifBlank { a.optString("title") }.ifBlank { t.name }.take(200)
    // A player in a frame asks in the name of that frame's site.
    val from = a.optString("page").takeIf(Address::isWeb) ?: t.url
    val long = a.optDouble("length", 0.0).takeIf { it.isFinite() && it > 0 } ?: 0.0
    val time = if (long >= 1) clock((long * 1000).toLong()) else ""
    class Way(val name: String, val note: String, val go: () -> Unit)
    fun keep(q: Stream.Quality) {
        fun go(safe: Boolean) { MainActivity.downloads!!.start(q, title, from, t.private, safe); say(if (safe) "Downloading privately" else "Downloading the video", "Show") { downloadsPage() } }
        cards.question("Download the video?", "$title\n\n${listOf(q.name, time).filter { it.isNotEmpty() }.joinToString(", ")}, from ${Address.site(t.url)}. It comes in pieces and is saved as one MP4 file.", buttons = listOfNotNull("Cancel" to {}, if (vault.possible(this)) "Privately" to { go(true) } else null, "Download" to { go(false) }))
    }
    fun ways(of: List<Loaded>, streams: List<Stream.Quality>, main: Boolean) =
        streams.map { q -> Way(q.name, if (main && long > 0 && q.rate > 0) "up to ${size((q.rate / 8 * long).toLong())}" else "MP4") { keep(q) } } +
        of.filter { !it.list }.map { f -> Way(if (main) (if (held) "This video" else "The video that plays") else f.url.substringBefore('?').substringAfterLast('/').take(60).ifEmpty { Address.site(f.url) }, if (f.size > 0) size(f.size) else "MP4") { fetchFile(f.url, from, film = title) } }
    fun card(name: String, about: String, l: List<Way>) {
        val col = cards.column()
        col.addView(text(name, 15f, Look.TEXT, 500).apply { setPadding(dp(18), dp(18), dp(18), dp(if (about.isEmpty()) 8 else 2)) })
        if (about.isNotEmpty()) col.addView(text(about, 13f, Look.MUTED).apply { setPadding(dp(18), dp(2), dp(18), dp(8)) })
        for (w in l.take(9)) col.addView(cards.item(Icon(this, if (w.note == ELSE) Look.LIST else Look.VIDEO, 20, Look.SOFT), w.name, w.note.takeIf { it != ELSE } ?: "") { cards.close(true); w.go() })
        cards.open(col)
    }
    fun look(l: List<Loaded>, length: Double, then: (List<Stream.Quality>, String) -> Unit) = l.filter { it.list }.map { it.url }.let { if (it.isEmpty()) then(emptyList(), "") else MainActivity.downloads!!.qualities(it, from, t.private, length, then) }
    fun none(why: String) = say(why.ifEmpty { if (Address.host(t.url).endsWith("youtube.com")) "YouTube doesn’t hand out its videos as files" else if (a.optBoolean("guarded")) "This video is copy-protected and can’t be saved" else "No video that can be saved was found. Let it play for a moment, then try again" })
    fun others(why: String) = look(rest, 0.0) { q, no ->
        val l = ways(rest, q, false)
        if (l.isEmpty()) none(why.ifEmpty { no }) else if (l.size == 1) l[0].go() else card(if (mine.isEmpty()) "Download the video" else "Other videos on this page", "", l)
    }
    look(mine, long) { q, why ->
        val l = ways(mine, q, true)
        // What was pointed at needs no other choice beside it.
        if (held && l.size == 1) { l[0].go(); return@look }
        when {
            l.isEmpty() -> others(why)
            l.size == 1 && rest.isEmpty() -> l[0].go()
            else -> card("Download the video", listOf(title, time).filter { it.isNotEmpty() }.joinToString("  "), l.take(8) + if (rest.isEmpty()) emptyList() else listOf(Way("Other videos on this page", ELSE) { others("") }))
        }
    }
}
private const val ELSE = "else"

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
