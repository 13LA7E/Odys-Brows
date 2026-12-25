package browser.constellations

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Intent
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.net.Uri
import android.os.Bundle
import android.os.PersistableBundle
import android.text.format.Formatter
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.widget.FrameLayout
import android.widget.LinearLayout
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoView
import org.mozilla.geckoview.WebResponse
import kotlin.math.max

class MainActivity : Activity(), Pages.Ui, Helm.Actions, Trail.Actions {
    private lateinit var tabs: Tabs
    private lateinit var pages: Pages
    private lateinit var root: FrameLayout
    private lateinit var home: Home
    private lateinit var behind: View
    private lateinit var web: GeckoView
    private lateinit var corners: View
    private lateinit var dim: View
    private lateinit var trail: Trail
    lateinit var cards: Cards
        private set
    private lateinit var helm: Helm
    private lateinit var pill: Pill
    private lateinit var notice: LinearLayout
    private var top = 0
    private var bottom = 0
    private var left = 0
    private var right = 0
    private var keyboard = 0
    private var full = false
    private var small = false
    private var lastY = 0
    private var moved = 0
    private var filePick: ((List<Uri>) -> Unit)? = null
    private val save = Runnable { tabs.save() }

    override fun onCreate(saved: Bundle?) {
        super.onCreate(null) // the tabs keep themselves
        Engine.start(this)
        tabs = Engine.tabs
        pages = Pages(tabs, this)
        // A page kept from an earlier window of the app still talks to that one; it is opened anew from its state.
        tabs.open.forEach(pages::sleep)
        if (downloads == null) downloads = Downloads(this)
        build()
        if (saved != null || !open(intent)) show(tabs.active)
    }

    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); open(intent) }

    /** An address from another app. False when there is none. */
    private fun open(i: Intent?): Boolean {
        val url = i?.takeIf { it.action == Intent.ACTION_VIEW }?.dataString ?: return false
        if (!Address.isWeb(url) || Address.host(url).isEmpty() || i.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return false
        closeAll()
        val t = if (tabs.active.isHome) tabs.active else tabs.add()
        t.fromOutside = true
        t.guessed = false
        pages.load(t, url)
        show(t)
        return true
    }

    // --- Layout ---

    private fun build() {
        window.setDecorFitsSystemWindows(false)
        window.isNavigationBarContrastEnforced = false
        root = FrameLayout(this).apply { setBackgroundColor(Look.BG); clipChildren = false }
        behind = Sky(this, 40, 14)
        home = Home(this) { show(it) }
        web = GeckoView(this).apply { coverUntilFirstPaint(Look.BG); isFocusable = true; isFocusableInTouchMode = true }
        corners = object : View(this) {
            private val black = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Look.BG }
            private val shape = Path()
            override fun onDraw(c: Canvas) {
                val r = dp(16f); val w = width.toFloat()
                shape.reset(); shape.fillType = Path.FillType.EVEN_ODD
                shape.addRect(0f, 0f, w, r, Path.Direction.CW)
                shape.addRoundRect(0f, 0f, w, r * 3, r, r, Path.Direction.CW)
                c.save(); c.clipRect(0f, 0f, w, r); c.drawPath(shape, black); c.restore()
            }
        }
        dim = View(this).apply { setBackgroundColor(0x80000000.toInt()); alpha = 0f; visibility = View.INVISIBLE; setOnClickListener { closeAll() }; importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO }
        trail = Trail(this, this)
        cards = Cards(this) { open, dark -> shade(open && dark || trail.isOpen); if (!open && helm.mode == Helm.Mode.EDIT) endTyping() }
        helm = Helm(this, this)
        pill = Pill(this) { shrink(false) }
        pill.visibility = View.INVISIBLE; pill.alpha = 0f; pill.tag = false
        notice = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL; background = round(Look.SURFACE, dp(20f)); elevation = dp(12f); visibility = View.INVISIBLE; alpha = 0f; tag = false; setPadding(dp(18), 0, dp(8), 0) }
        root.addView(behind, -1, dp(80))
        root.addView(web, FrameLayout.LayoutParams(-1, -1))
        root.addView(corners, FrameLayout.LayoutParams(-1, dp(16)))
        root.addView(home, -1, -1)
        root.addView(dim, -1, -1)
        root.addView(trail, FrameLayout.LayoutParams(-1, -1, Gravity.BOTTOM))
        root.addView(cards, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        root.addView(notice, FrameLayout.LayoutParams(-1, dp(56), Gravity.BOTTOM))
        root.addView(helm, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        root.addView(pill, FrameLayout.LayoutParams(-2, dp(48), Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL))
        setContentView(root)
        root.setOnApplyWindowInsetsListener { _, i ->
            val bars = i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            top = bars.top; bottom = bars.bottom
            keyboard = if (i.isVisible(WindowInsets.Type.ime())) i.getInsets(WindowInsets.Type.ime()).bottom else 0
            if (keyboard == 0 && helm.mode == Helm.Mode.EDIT && wasTyping) closeAll()
            wasTyping = keyboard > 0
            left = bars.left; right = bars.right
            place()
            i
        }
        // The first insets come before the first size, and turning the phone changes the size alone.
        root.addOnLayoutChangeListener { _, l, t, r, b, ol, ot, or, ob -> if (r - l != or - ol || b - t != ob - ot) root.post { place(); if (tabs.active.isHome) home.fill(tabs) } }
    }

    private var wasTyping = false

    private fun View.put(change: FrameLayout.LayoutParams.() -> Unit) { val p = layoutParams as FrameLayout.LayoutParams; p.change(); layoutParams = p }

    private fun place() {
        val w = root.width.takeIf { it > 0 } ?: resources.displayMetrics.widthPixels
        // On a wide screen the bar and its cards stay within a thumb's reach.
        val side = max(dp(12), (w - left - right - dp(560)) / 2)
        val under = if (keyboard > 0) keyboard + dp(12) else max(dp(28), bottom + dp(8))
        val pageTop = if (full) 0 else top
        web.put { topMargin = pageTop; bottomMargin = if (helm.mode == Helm.Mode.SHOW && !cards.isOpen) keyboard else 0; leftMargin = if (full) 0 else left; rightMargin = if (full) 0 else right }
        corners.put { topMargin = pageTop; leftMargin = left; rightMargin = right }
        home.setPadding(left, max(0, top - dp(40)), right, 0)
        for (v in listOf(helm, cards, notice)) v.put { leftMargin = left + side; rightMargin = right + side }
        helm.put { bottomMargin = under }
        cards.put { bottomMargin = under + dp(68); topMargin = top + dp(16) }
        notice.put { bottomMargin = under + dp(68) }
        pill.put { bottomMargin = max(dp(18), bottom - dp(2)) }
        trail.put { height = minOf(dp(716) + bottom, max(dp(280), root.height - top - dp(16))); leftMargin = left + if (side > dp(12)) side - dp(12) else 0; rightMargin = right + if (side > dp(12)) side - dp(12) else 0 }
        trail.room(under + dp(68))
        bars()
    }

    /** What is seen of bar and pill, and how much room the page keeps free for them. */
    private fun bars() {
        val typingInPage = keyboard > 0 && helm.mode == Helm.Mode.SHOW && !cards.isOpen && !trail.isOpen
        val hidden = full || typingInPage
        val pillNow = small && !tabs.active.isHome && !trail.isOpen && !cards.isOpen && helm.mode == Helm.Mode.SHOW
        helm.appear(!hidden && !pillNow, dp(16f))
        pill.appear(!hidden && pillNow, dp(8f))
        val room = if (hidden) 0 else max(dp(28), bottom + dp(8)) + dp(68)
        if (room != kept) { kept = room; web.setDynamicToolbarMaxHeight(room) }
        web.setVerticalClipping(if (pillNow && !hidden) -(room - max(dp(18), bottom - dp(2)) - dp(44)).coerceAtLeast(0) else 0)
    }

    private var kept = -1

    /** While it fades, taps go to the page again. */
    private fun shade(on: Boolean) { dim.isClickable = on; dim.appear(on) }

    private fun shrink(on: Boolean) { if (small != on) { small = on; moved = 0; bars() } }

    // --- Tabs ---

    private fun show(t: Tab) {
        val before = tabs.active
        if (web.session != null && web.session !== t.session) {
            web.session?.let { s -> Engine.runtime.webExtensionController.setTabActive(s, false); if (!before.playing) s.setActive(false); s.setFocused(false) }
            web.releaseSession()
        }
        if (full) { full = false; systemBars(true) }
        tabs.active = t
        t.used = System.currentTimeMillis()
        small = false; lastY = 0; moved = 0
        if (t.isHome) { web.visibility = View.INVISIBLE; corners.visibility = View.INVISIBLE; home.visibility = View.VISIBLE; home.fill(tabs) } else {
            val s = pages.wake(t)
            home.visibility = View.INVISIBLE; web.visibility = View.VISIBLE; corners.visibility = View.VISIBLE
            attach(s)
        }
        if (trail.isOpen) trail.settle(false)
        bars()
        changed(t)
    }

    private fun attach(s: GeckoSession) {
        if (web.session !== s) { web.coverUntilFirstPaint(Look.BG); web.setSession(s) }
        s.setActive(true); s.setFocused(true)
        Engine.runtime.webExtensionController.setTabActive(s, true)
    }

    override fun isShown(tab: Tab) = tab === tabs.active && !isDestroyed

    override fun changed(tab: Tab) {
        if (isShown(tab)) { helm.state(tab, tabs.open.size); if (!tab.isHome) pill.state(tab) }
        if (trail.isOpen) trail.fill(tabs)
        root.removeCallbacks(save)
        root.postDelayed(save, 800)
    }

    override fun opened(tab: Tab, from: Tab) {
        // Shown once the engine has opened it, which is after this call.
        root.post { if (tab in tabs.open) { if (isShown(from) && tab.session?.isOpen == true) show(tab) else changed(tabs.active) } }
    }

    override fun wantsToClose(tab: Tab) { if (tab in tabs.open) shut(tab) }
    override fun lost(tab: Tab) { if (isShown(tab) && resumed) show(tab) }

    override fun shut(tab: Tab) {
        val was = tab === tabs.active
        val keep = trail.isOpen
        val next = tabs.remove(tab)
        if (was) {
            if (web.session === tab.session && tab.session != null) web.releaseSession()
            tabs.active = next
        }
        pages.sleep(tab)
        if (was) { show(next); if (keep) { trail.fill(tabs); trail.settle(true); shade(true) } }
        changed(tabs.active)
        if (tabs.active.isHome) home.fill(tabs)
    }

    override fun pick(tab: Tab) = show(tab)
    override fun fresh() { show(tabs.open.find { it.isHome } ?: tabs.add()); if (tabs.active.isHome) edit() }
    override fun relight(closed: Closed) = show(tabs.relight(closed))

    // --- The bar ---

    override fun back() { if (!goBack()) moveTaskToBack(true) }

    /** One step back: in the page, to the tab it came from, or to a new tab page. */
    private fun goBack(): Boolean {
        val t = tabs.active
        if (t.isHome) return false
        val from = tabs.open.find { it.id == t.parent }
        when {
            t.canBack && t.session != null -> t.session?.goBack()
            from != null -> shut(t)
            t.fromOutside -> { shut(t); return false }
            else -> { web.releaseSession(); pages.sleep(t); tabs.closed.add(0, Closed(t.name, t.url, t.state, System.currentTimeMillis())); t.url = ""; t.title = ""; t.state = null; t.canBack = false; show(t) }
        }
        return true
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        when {
            helm.mode != Helm.Mode.SHOW -> cancel()
            cards.isOpen -> cards.close()
            trail.isOpen -> trail.settle(false)
            full -> tabs.active.session?.exitFullScreen()
            else -> back()
        }
    }

    private fun closeAll() {
        if (helm.mode != Helm.Mode.SHOW) cancel()
        cards.close()
        if (trail.isOpen) trail.settle(false)
    }

    override fun edit() {
        if (trail.isOpen) trail.settle(false)
        cards.close()
        helm.begin(Helm.Mode.EDIT, tabs.active.url, HINT)
        shade(!tabs.active.isHome)
        if (tabs.active.isHome) home.animate().alpha(.35f).setDuration(Look.QUIET).start()
    }

    private fun endTyping() {
        helm.end()
        shade(trail.isOpen || cards.isOpen)
        home.animate().alpha(1f).setDuration(Look.QUIET).start()
        bars()
    }

    override fun cancel() {
        if (helm.mode == Helm.Mode.FIND) tabs.active.session?.takeIf { it.isOpen }?.finder?.clear()
        endTyping()
        cards.close()
    }

    override fun go(text: String) {
        if (text.isBlank()) { cancel(); return }
        val url = Address.of(text)
        val t = tabs.active
        t.guessed = url != null && !Address.isWeb(text.trim())
        endTyping()
        cards.close()
        pages.load(t, url ?: Address.search(text))
        show(t)
    }

    private var asked = 0

    override fun typed(text: String) {
        val mine = ++asked
        if (text.isBlank() || text == tabs.active.url) { cards.close(true); return }
        suggest(text, null)
        Engine.ask("calc", "text" to text) { a -> if (mine == asked && helm.mode == Helm.Mode.EDIT && a.has("text")) suggest(text, a.optString("text") to a.optString("copy")) }
    }

    /** Lowest is nearest to the thumb: the search. */
    private fun suggest(text: String, answer: Pair<String, String>?) {
        val col = cards.column()
        val typed = Address.of(text)
        val open = tabs.open.filter { !it.isHome && it !== tabs.active && text.lowercase().trim() in "${it.name} ${it.url}".lowercase() }.take(2)
        for (v in tabs.suggest(text, 3).filter { v -> open.none { it.url == v.url } }.reversed()) col.addView(cards.item(Icon(this, Look.CLOCK, 20, Look.MUTED), v.title.ifBlank { Address.site(v.url) }, Address.site(v.url)) { go(v.url) })
        for (t in open) col.addView(cards.item(star(16, Look.SOFT), t.name, "Open tab") { endTyping(); cards.close(true); show(t) })
        if (answer != null) {
            val row = cards.item(null, "= ${answer.first}", "Copy", spoken = "Answer: ${answer.first}") { copy(answer.second); cancel() }
            (row.getChildAt(0) as android.widget.TextView).apply { textSize = 22f; setTextColor(Look.STRONG) }
            row.minimumHeight = dp(68)
            col.addView(row, 0)
        }
        if (typed != null) col.addView(cards.item(Icon(this, Look.UP, 20, Look.SOFT), text.trim(), "Open") { go(text) })
        else col.addView(cards.item(Icon(this, Look.FIND, 20, Look.SOFT), text.trim(), "Search") { go(text) })
        cards.open(col, dim = !tabs.active.isHome, update = true) { if (helm.mode == Helm.Mode.EDIT) endTyping() }
    }

    override fun trail() { if (trail.isOpen) trail.settle(false) else { cards.close(); trail.fill(tabs); trail.toActive(tabs); trail.settle(true); shrink(false) } }

    override fun pull(up: Float, speed: Float?) {
        if (speed == null) {
            if (!trail.isOpen && trail.visibility != View.VISIBLE) { cards.close(); trail.fill(tabs); trail.toActive(tabs) }
            trail.at(up / (trail.height * .6f))
        } else trail.settle(up > dp(140) && speed > -dp(300f) || speed > dp(500f))
    }

    override fun opened(share: Float) {
        dim.animate().cancel()
        dim.tag = share > 0
        dim.isClickable = share > 0 || cards.isOpen
        dim.visibility = if (share > 0 || cards.isOpen) View.VISIBLE else View.INVISIBLE
        dim.alpha = if (cards.isOpen) 1f else share
        if (share == 0f || share == 1f) bars()
    }

    override fun step(by: Int) {
        val all = tabs.tree().map { it.first }
        val i = all.indexOf(tabs.active) + by
        if (i in all.indices) show(all[i]) else if (i == all.size && !tabs.active.isHome) show(all.find { it.isHome } ?: tabs.add())
    }

    override fun scrolled(tab: Tab, y: Int) {
        if (!isShown(tab)) return
        val d = y - lastY
        lastY = y
        if (d > 0 != moved > 0) moved = 0
        moved += d
        if (y <= dp(8)) shrink(false) else if (moved > dp(24)) shrink(true) else if (moved < -dp(24)) shrink(false)
    }

    override fun showBar(tab: Tab) { if (isShown(tab)) shrink(false) }

    // --- Page menu ---

    override fun menu() {
        if (trail.isOpen) trail.settle(false)
        val t = tabs.active
        val col = cards.column()
        if (!t.isHome) {
            col.addView(text(t.name, 15f, Look.TEXT, 500).apply { setPadding(dp(18), dp(18), dp(18), 0) })
            col.addView(text(Address.site(t.url), 13f, Look.MUTED).apply { setPadding(dp(18), dp(4), dp(18), dp(8)) })
            val row = LinearLayout(this).apply { setPadding(dp(8), dp(4), dp(8), dp(4)) }
            fun act(name: String, icon: String, able: Boolean = true, does: () -> Unit) = row.addView(LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER
                addView(android.widget.ImageView(context).apply { setImageDrawable(Icon(context, icon, 20, Look.SOFT)) })
                addView(text(name, 12.5f, Look.SOFT).apply { gravity = Gravity.CENTER; setPadding(0, dp(6), 0, 0) })
                contentDescription = name
                background = press(null, dp(16f))
                alpha = if (able) 1f else .35f
                isEnabled = able
                setOnClickListener { cards.close(true); does() }
            }, LinearLayout.LayoutParams(0, dp(64), 1f))
            act("Back", Look.BACK) { back() }
            act("Forward", Look.FORWARD, t.canForward) { t.session?.goForward() }
            if (t.progress < 100) act("Stop", Look.CLOSE) { t.session?.stop() } else act("Reload", Look.RELOAD) { t.session?.reload() }
            act("Share", Look.SHARE) { share(t.url, t.title) }
            col.addView(row)
            col.addView(cards.line())
            val sw = Cards.Switch(this, true)
            val shields = cards.item(Icon(this, Look.SHIELD, 20, Look.SOFT), "Shields", " ", sw) {
                sw.on = !sw.on
                Engine.ask("switch", "url" to t.url, "on" to sw.on) { t.session?.reload() }
                cards.close(true)
            }
            val note = shields.getChildAt(2) as android.widget.TextView
            col.addView(shields)
            Engine.ask("state", "url" to t.url) { a ->
                sw.on = !a.optBoolean("off")
                note.text = if (sw.on) "${a.optInt("count")} blocked" else "Off for this site"
                shields.contentDescription = "Shields ${if (sw.on) "on" else "off"}, ${note.text}"
            }
            col.addView(cards.item(Icon(this, Look.FIND, 20, Look.SOFT), "Find in page") { cards.close(true); shrink(false); helm.begin(Helm.Mode.FIND, "", "Find in page") })
        } else col.setPadding(0, dp(6), 0, dp(6))
        val busy = downloads!!.jobs.count { it.running }
        col.addView(cards.item(Icon(this, Look.SAVE, 20, Look.SOFT), "Downloads", if (busy > 0) "$busy running" else "") { cards.close(true); showDownloads() })
        if (t.isHome) col.addView(cards.item(Icon(this, Look.INFO, 20, Look.SOFT), "About Constellations", BuildConfig.VERSION_NAME) { about() })
        cards.open(col)
        bars()
    }

    private fun about() = cards.question("Constellations ${BuildConfig.VERSION_NAME}, a first trial",
        "This version keeps tabs, blocks ads and trackers, and downloads files. It has no sync, AI, passwords, spaces or private tabs yet, and does not update itself.\n\n" +
            "The engine is Mozilla’s GeckoView, under the Mozilla Public License 2.0; its source is at archive.mozilla.org/pub/firefox/releases/162.0/source. Letters: Familjen Grotesk, SIL Open Font License. Lists of ads: EasyList and EasyPrivacy.",
        buttons = listOf("Close" to {}, "Look for a new version" to { val t = tabs.add(); pages.load(t, "https://github.com/13LA7E/Odys-Brows/releases"); show(t) }))

    override fun find(text: String, back: Boolean) {
        val f = tabs.active.session?.finder ?: return
        if (text.isEmpty()) { f.clear(); helm.matches(""); return }
        f.setDisplayFlags(GeckoSession.FINDER_DISPLAY_HIGHLIGHT_ALL)
        f.find(text, if (back) GeckoSession.FINDER_FIND_BACKWARDS else GeckoSession.FINDER_FIND_FORWARD).accept { r -> if (helm.mode == Helm.Mode.FIND && r != null) helm.matches(if (r.found) "${r.current} of ${if (r.total < 0) "many" else r.total}" else "None") }
    }

    override fun pressed(tab: Tab, element: GeckoSession.ContentDelegate.ContextElement) {
        if (!isShown(tab)) return
        val link = element.linkUri?.takeIf(Address::isWeb)
        val image = element.srcUri?.takeIf { element.type == GeckoSession.ContentDelegate.ContextElement.TYPE_IMAGE && Address.isWeb(it) }
        val main = link ?: image ?: return
        val col = cards.column()
        col.addView(text((element.linkText ?: element.altText ?: "").trim().ifEmpty { Address.site(main) }, 15f, Look.TEXT, 500).apply { setPadding(dp(18), dp(18), dp(18), 0) })
        col.addView(text(main, 13f, Look.MUTED).apply { setPadding(dp(18), dp(4), dp(18), dp(8)) })
        fun beside(url: String, go: Boolean) { val t = tabs.add(url, tab); if (go) show(t) else { t.title = element.linkText?.trim() ?: ""; changed(tab) } }
        if (link != null) {
            col.addView(cards.item(Icon(this, Look.PLUS, 20, Look.SOFT), "Open in a new tab") { cards.close(true); beside(link, false) })
            col.addView(cards.item(star(18, Look.SOFT), "Open and go there") { cards.close(true); beside(link, true) })
        }
        if (image != null) col.addView(cards.item(Icon(this, Look.PLUS, 20, Look.SOFT), "Open the picture") { cards.close(true); beside(image, true) })
        col.addView(cards.item(Icon(this, Look.COPY, 20, Look.SOFT), "Copy the address") { cards.close(true); copy(main) })
        col.addView(cards.item(Icon(this, Look.SHARE, 20, Look.SOFT), "Share") { cards.close(true); share(main, null) })
        cards.open(col)
    }

    // --- Downloads and other apps ---

    override fun download(tab: Tab, response: WebResponse) {
        val d = downloads!!
        val job = d.describe(response)
        // A tab that was only opened for the file has nothing to show, and goes again.
        val empty = tab.parent != 0 && tab.state == null && tab.title.isEmpty()
        if (!isShown(tab) && !(empty && tab.parent == tabs.active.id)) { runCatching { response.body?.close() }; return }
        if (empty) root.post { if (tab in tabs.open) { tab.url = ""; shut(tab) } }
        val from = Address.site(response.uri).ifEmpty { Address.site(tab.url) }
        val no = { runCatching { response.body?.close() }; Unit }
        val size = if (job.size > 0) Formatter.formatShortFileSize(this, job.size) + " from " else "From "
        cards.question("Download ${job.name}?", size + from + if (job.name.endsWith(".apk", true)) "\n\nThis is an app. Only keep it if you trust the site." else "",
            buttons = listOf("Cancel" to no, "Download" to {
                say("Downloading ${job.name}")
                d.start(response, job) { j -> if (!isDestroyed) { if (j.failed) say(if (j.stopped) "Download stopped" else "${j.name} could not be downloaded") else say("${j.name} is in Downloads", "Open") { openFile(j) } } }
            }), closed = no)
        bars()
    }

    private fun showDownloads() {
        val list = downloads!!.jobs
        val col = cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
        for (j in list.take(6)) col.addView(cards.item(Icon(this, Look.SAVE, 20, Look.SOFT), j.name, when {
            j.running && j.size > 0 -> "${(j.done * 100 / j.size).coerceAtMost(100)}%, stop"
            j.running -> Formatter.formatShortFileSize(this, j.done) + ", stop"
            j.failed -> "Not finished"
            else -> "Open"
        }) { cards.close(true); if (j.running) j.stopped = true else if (!j.failed) openFile(j) })
        if (list.isEmpty()) col.addView(cards.item(null, "Nothing downloaded since the app was opened") { cards.close(true) })
        col.addView(cards.item(Icon(this, Look.SHARE, 20, Look.SOFT), "Show all in Android’s Downloads") { cards.close(true); start(Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS)) })
        cards.open(col)
    }

    private fun openFile(j: Downloads.Job) { j.file?.let { start(Intent(Intent.ACTION_VIEW).setDataAndType(it, j.type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)) } }

    private fun start(i: Intent): Boolean = try { startActivity(i); true } catch (_: android.content.ActivityNotFoundException) { say("No app here can open this"); false } catch (_: SecurityException) { say("Android did not allow this"); false }

    override fun otherApp(tab: Tab, intent: Intent, fallback: String?) = cards.question("Open another app?", "${Address.site(tab.url)} wants to open ${intent.dataString?.take(200)}",
        buttons = listOf("Stay here" to { fallback?.let { pages.load(tab, it) } ?: Unit }, "Open" to { if (!start(intent)) fallback?.let { pages.load(tab, it) } }))

    override fun protectedVideo(tab: Tab, answer: (Boolean) -> Unit) {
        if (!isShown(tab)) { answer(false); return }
        cards.question("${Address.site(tab.url)} wants to play protected video", "For this Android gives the site a number that stands for your phone. Films and series need it.", buttons = listOf("No" to { answer(false) }, "Allow" to { answer(true) })) { answer(false) }
    }

    fun share(words: String, title: String?) { start(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, words).putExtra(Intent.EXTRA_SUBJECT, title), null)) }

    private fun copy(words: String) {
        val clip = ClipData.newPlainText("", words)
        clip.description.extras = PersistableBundle().apply { putBoolean(if (android.os.Build.VERSION.SDK_INT >= 33) ClipDescription.EXTRA_IS_SENSITIVE else "android.content.extra.IS_SENSITIVE", false) }
        getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
        if (android.os.Build.VERSION.SDK_INT < 33) say("Copied") // newer Android says so by itself
    }

    @Suppress("DEPRECATION")
    fun pickFiles(types: Array<String>, many: Boolean, done: (List<Uri>) -> Unit) {
        filePick?.invoke(emptyList())
        filePick = done
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(types.singleOrNull() ?: "*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many)
        if (types.size > 1) i.putExtra(Intent.EXTRA_MIME_TYPES, types)
        try { startActivityForResult(i, 1) } catch (_: android.content.ActivityNotFoundException) { filePick = null; done(emptyList()) }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(code: Int, result: Int, data: Intent?) {
        val done = filePick ?: return
        filePick = null
        val several = data?.clipData?.let { c -> (0 until c.itemCount).mapNotNull { c.getItemAt(it).uri } }
        done(if (result != RESULT_OK) emptyList() else several ?: listOfNotNull(data?.data))
    }

    private val hush = Runnable { notice.appear(false, dp(12f)) }

    /** A line above the bar that goes away by itself. */
    fun say(words: String, action: String? = null, does: () -> Unit = {}) {
        notice.removeAllViews()
        notice.addView(text(words, 14f), LinearLayout.LayoutParams(0, dp(56), 1f))
        if (action != null) notice.addView(text(action, 14f, Look.ACCENT, 500).apply { gravity = Gravity.CENTER; setPadding(dp(14), 0, dp(14), 0); background = press(null, dp(24f)); setOnClickListener { hush.run(); does() } }, -2, dp(48))
        notice.appear(true)
        notice.announceSoon(words)
        root.removeCallbacks(hush)
        root.postDelayed(hush, if (action != null) 7000 else 3000)
    }

    private fun View.announceSoon(words: String) { accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE; contentDescription = words }

    // --- Full screen, coming and going ---

    override fun fullscreen(tab: Tab, on: Boolean) {
        if (!isShown(tab)) return
        full = on
        corners.visibility = if (on) View.INVISIBLE else View.VISIBLE
        systemBars(!on)
        root.requestApplyInsets()
        bars()
    }

    private fun systemBars(on: Boolean) {
        window.insetsController?.run {
            systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (on) show(WindowInsets.Type.systemBars()) else hide(WindowInsets.Type.systemBars())
        }
    }

    private var resumed = false
    override fun onResume() { super.onResume(); resumed = true; if (tabs.active.isHome) home.fill(tabs) else if (tabs.active.session == null) show(tabs.active) }
    override fun onPause() { super.onPause(); resumed = false; root.removeCallbacks(save); tabs.save() }
    override fun onDestroy() { tabs.active.session?.let { if (web.session === it) web.releaseSession() }; super.onDestroy() }

    companion object {
        @SuppressLint("StaticFieldLeak") // holds the application's own helper only
        private var downloads: Downloads? = null
    }
}
