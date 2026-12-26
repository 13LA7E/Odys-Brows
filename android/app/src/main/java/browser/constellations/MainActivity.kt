package browser.constellations

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.net.Uri
import android.os.Bundle
import android.os.PersistableBundle
import android.text.format.Formatter
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsAnimation
import android.view.WindowInsetsController
import android.widget.FrameLayout
import android.widget.LinearLayout
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.WebResponse
import java.util.concurrent.Executors
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min

class MainActivity : Activity(), Pages.Ui, Helm.Actions, Trail.Actions {
    private lateinit var tabs: Tabs
    private lateinit var pages: Pages
    private lateinit var root: FrameLayout
    private lateinit var home: Home
    private lateinit var behind: View
    private lateinit var wish: android.widget.ImageView
    private lateinit var web: Web
    private lateinit var stage: Stage
    private lateinit var dock: FrameLayout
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
        home = Home(this) { show(it) }.apply { visibility = View.INVISIBLE }
        wish = android.widget.ImageView(this).apply { setImageDrawable(star(22, Look.SOFT)); alpha = 0f; importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO }
        stage = Stage(this)
        dock = FrameLayout(this).apply { clipChildren = false; elevation = dp(16f) }
        web = Web(this, ::pulled).apply { coverUntilFirstPaint(Look.BG); isFocusable = true; isFocusableInTouchMode = true }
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
        pill = Pill(this, helm) { shrink(false) }
        pill.visibility = View.INVISIBLE
        notice = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL; background = round(Look.SURFACE, dp(20f)); elevation = dp(12f); visibility = View.INVISIBLE; alpha = 0f; tag = false; setPadding(dp(18), 0, dp(8), 0) }
        root.addView(behind, -1, dp(80))
        root.addView(wish, FrameLayout.LayoutParams(dp(22), dp(22), Gravity.CENTER_HORIZONTAL))
        root.addView(web, FrameLayout.LayoutParams(-1, -1))
        root.addView(corners, FrameLayout.LayoutParams(-1, dp(16)))
        root.addView(home, -1, -1)
        root.addView(stage, -1, -1)
        root.addView(dim, -1, -1)
        root.addView(trail, FrameLayout.LayoutParams(-1, -1, Gravity.BOTTOM))
        root.addView(dock, -1, -1)
        dock.addView(cards, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        dock.addView(notice, FrameLayout.LayoutParams(-1, dp(56), Gravity.BOTTOM))
        dock.addView(helm, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        dock.addView(pill, FrameLayout.LayoutParams(-2, dp(48), Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL))
        setContentView(root)
        // The bar and what stands on it ride on the keyboard while that comes and goes.
        root.setWindowInsetsAnimationCallback(object : WindowInsetsAnimation.Callback(DISPATCH_MODE_STOP) {
            private var was = 0
            private fun mine(a: WindowInsetsAnimation) = a.typeMask and WindowInsets.Type.ime() != 0
            override fun onPrepare(a: WindowInsetsAnimation) { if (mine(a)) was = under() }
            override fun onStart(a: WindowInsetsAnimation, b: WindowInsetsAnimation.Bounds): WindowInsetsAnimation.Bounds { if (mine(a)) dock.translationY = (under() - was).toFloat(); return b }
            override fun onProgress(i: WindowInsets, running: MutableList<WindowInsetsAnimation>): WindowInsets {
                if (running.any(::mine)) dock.translationY = (under() - under(i.getInsets(WindowInsets.Type.ime()).bottom)).toFloat()
                return i
            }
            override fun onEnd(a: WindowInsetsAnimation) { if (mine(a)) dock.translationY = 0f }
        })
        if (android.os.Build.VERSION.SDK_INT >= 35) for (v in listOf(root, home, stage, trail, dock, helm, web)) v.requestedFrameRate = View.REQUESTED_FRAME_RATE_CATEGORY_HIGH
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

    /** From the bottom of the screen to the bar. */
    private fun under(keys: Int = keyboard) = max(keys + if (keys > 0) dp(12) else 0, max(dp(28), bottom + dp(8)))

    private fun place() {
        val w = root.width.takeIf { it > 0 } ?: resources.displayMetrics.widthPixels
        // On a wide screen the bar and its cards stay within a thumb's reach.
        val side = max(dp(12), (w - left - right - dp(560)) / 2)
        val under = under()
        val pageTop = if (full) 0 else top
        web.put { topMargin = pageTop; bottomMargin = if (helm.mode == Helm.Mode.SHOW && !cards.isOpen) keyboard else 0; leftMargin = if (full) 0 else left; rightMargin = if (full) 0 else right }
        stage.page.set(if (full) 0f else left.toFloat(), pageTop.toFloat(), (w - if (full) 0 else right).toFloat(), root.height.toFloat())
        stage.corners(if (full) 0f else dp(16f))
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
        hiddenNow = hidden
        helm.appear(!hidden, dp(16f))
        val room = if (hidden) 0 else max(dp(28), bottom + dp(8)) + dp(68)
        if (room != kept) { kept = room; web.setDynamicToolbarMaxHeight(room) }
        freed = if (hidden) 0 else (room - max(dp(18), bottom - dp(2)) - dp(44)).coerceAtLeast(0)
        if (pillNow != pilled) { pilled = pillNow; morph.run(if (pillNow) 1000f else 0f) } else if (!morph.isRunning) morph.put(morph.at)
    }

    private var hiddenNow = false
    private var pilled = false
    /** What the page gains at its bottom when the bar is a pill. */
    private var freed = 0
    /** The bar draws together into the pill (1000) and back (0); what a page fixes to its bottom goes with it. */
    private val morph = Spring { v ->
        val s = (v / 1000).coerceIn(0f, 1f)
        val lower = (helm.layoutParams as FrameLayout.LayoutParams).bottomMargin + dp(28f) - (pill.layoutParams as FrameLayout.LayoutParams).bottomMargin - dp(24f)
        helm.shrink(s, pill.wide, lower)
        pill.alpha = ((s - .5f) * 2).coerceAtLeast(0f)
        pill.visibility = if (s > .5f && !hiddenNow) View.VISIBLE else View.INVISIBLE
        web.setVerticalClipping(-(freed * s).toInt())
    }

    private var kept = -1

    /** While it fades, taps go to the page again. */
    private fun shade(on: Boolean) { dim.isClickable = on; dim.appear(on) }

    private fun shrink(on: Boolean) { if (small != on) { small = on; moved = 0; bars() } }

    // --- Tabs ---

    private enum class Way { FADE, HELD, PLAIN }

    /** `how`: HELD when the stage already shows the page. `old`: the tab whose page was there. */
    private fun show(t: Tab, how: Way = Way.FADE, old: Tab = tabs.active) {
        val before = tabs.active
        val fromHome = home.visibility == View.VISIBLE
        val there = web.session != null && web.session === t.session && web.visibility == View.VISIBLE && !t.isHome
        if (covered != null && covered !== t) { covered = null; stage.away() }
        if (web.session != null && web.session !== t.session) {
            web.session?.let { s -> Engine.runtime.webExtensionController.setTabActive(s, false); if (!before.playing) s.setActive(false); s.setFocused(false) }
            web.releaseSession()
        }
        if (full) { full = false; systemBars(true) }
        tabs.active = t
        t.used = System.currentTimeMillis()
        small = false; lastY = 0; moved = 0
        web.used = false
        if (t.isHome) {
            web.visibility = View.INVISIBLE; corners.visibility = View.INVISIBLE; home.visibility = View.VISIBLE; home.fill(tabs)
            home.animate().cancel()
            val picture = old.picture
            if (how == Way.FADE && !fromHome && picture != null) { home.alpha = 1f; stage.leave(picture) }
            else if (how == Way.FADE && !fromHome) { home.alpha = 0f; home.animate().alpha(1f).setDuration(Motion.CALM).setInterpolator(Motion.OUT).start() } else home.alpha = 1f
            old.takeIf { it.isHome }?.picture = null
        } else {
            val s = pages.wake(t)
            if (!there) {
                covered = t; ready = false; changing = how == Way.FADE
                root.removeCallbacks(giveUp)
                // A page that is in memory is there at once; a new one shows its star and name until it has something.
                root.postDelayed(giveUp, if (t.painted) 400 else 12_000)
                if (how == Way.FADE) stage.change(if (fromHome) null else old.picture, t) { if (covered === t) { changing = false; if (!sliding) home.visibility = View.INVISIBLE; uncover() } }
            }
            if (there || how != Way.FADE) home.visibility = View.INVISIBLE
            web.visibility = View.VISIBLE; corners.visibility = View.VISIBLE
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

    // The stage stands before a page until the page has drawn itself.
    private var covered: Tab? = null
    private var ready = false
    private var changing = false
    private val giveUp = Runnable { ready = true; uncover() }
    private fun uncover() { if (covered != null && ready && !changing) { covered = null; root.removeCallbacks(giveUp); stage.lift() } }
    /** A frame or two later, when what the engine reports is also on the screen. */
    private fun soon() { root.removeCallbacks(giveUp); root.postDelayed(giveUp, 40) }
    override fun painted(tab: Tab, whole: Boolean) { if (tab === covered && whole) soon() }

    private val artist = Executors.newSingleThreadExecutor()

    /** Keeps how the page looks now, at half its size, for the next change of tabs. */
    private fun picture() {
        val t = tabs.active
        if (t.isHome || !t.painted || covered != null || full || keyboard > 0 || web.session == null || web.session !== t.session || web.translationX != 0f || web.translationY != 0f) return
        web.capturePixels().accept({ whole ->
            if (whole != null) artist.execute {
                val half = Bitmap.createScaledBitmap(whole, whole.width / 2, whole.height / 2, true)
                val kept = half.copy(Bitmap.Config.HARDWARE, false) ?: half
                root.post { if (t in tabs.open && !t.isHome) { t.picture = kept; tabs.open.filter { it.picture != null }.sortedByDescending { it.used }.drop(10).forEach { it.picture = null } } }
            }
        }, { })
    }
    private val pictureSoon = Runnable { picture() }
    override fun touched() = picture()

    @Deprecated("Deprecated in Java")
    override fun onTrimMemory(level: Int) { super.onTrimMemory(level); if (level >= TRIM_MEMORY_BACKGROUND) tabs.open.forEach { it.picture = null } }

    override fun isShown(tab: Tab) = tab === tabs.active && !isDestroyed

    override fun changed(tab: Tab) {
        if (isShown(tab)) {
            helm.state(tab, tabs.open.size)
            if (!tab.isHome) pill.state(tab)
            if (tab.progress == 100) { root.removeCallbacks(pictureSoon); root.postDelayed(pictureSoon, 700); if (tab === covered && !tab.isHome && !ready) soon() }
        }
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
        if (was) { show(next, old = tab); if (keep) { trail.fill(tabs); trail.settle(true); shade(true) } }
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
        if (tabs.active.isHome) home.animate().alpha(.35f).setDuration(Motion.CALM).start()
    }

    private fun endTyping() {
        helm.end()
        shade(trail.isOpen || cards.isOpen)
        if (home.visibility == View.VISIBLE) home.animate().alpha(1f).setDuration(Motion.CALM).start()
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

    // --- Sideways: the page goes with the finger, the next one comes behind it ---

    private var sliding = false
    private var side = 0
    private var next: Tab? = null
    private var fresh = false
    private val slide = Spring(::slid)
    private val stride get() = root.width + dp(16f)
    private val nextIsHome get() = !tabs.active.isHome && (fresh || next?.isHome == true)

    private fun slid(x: Float) {
        if (tabs.active.isHome) home.translationX = x else { web.translationX = x; corners.translationX = x }
        if (nextIsHome) home.translationX = x + side * stride else stage.translationX = x + side * stride
    }

    private fun aim(way: Int) {
        if (way == side) return
        if (side != 0) { if (nextIsHome) home.visibility = View.INVISIBLE else stage.away() }
        side = way
        val all = tabs.tree().map { it.first }
        next = all.getOrNull(all.indexOf(tabs.active) + way)
        if (next == null && way == 1 && !tabs.active.isHome) next = all.find { it.isHome }
        fresh = next == null && way == 1 && !tabs.active.isHome // beyond the last tab lies a new one
        if (nextIsHome) { val t = next ?: Tab(0); home.fill(tabs, t, t.takeIf { fresh }); home.animate().cancel(); home.alpha = 1f; home.visibility = View.VISIBLE } else next?.let(stage::hold)
    }

    override fun slide(dx: Float, speed: Float?) {
        if (speed == null) {
            slide.finish() // a quick second swipe
            if (!sliding) { cards.close(); if (covered != null) { covered = null; stage.away() }; sliding = true; side = 0 }
            aim(if (dx < 0) 1 else -1)
            slide.put(if (fresh || next != null) dx else dx * .2f)
        } else if (sliding) {
            val go = (fresh || next != null) && (slide.at + speed * .15f) * -side > root.width * .35f
            if (go) { helm.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK); helm.state(next ?: Tab(0), tabs.open.size + if (fresh) 1 else 0) }
            slide.run(if (go) -side * stride else 0f, speed) { arrive(go) }
        }
    }

    private fun arrive(there: Boolean) {
        val t = if (fresh) null else next
        val toHome = nextIsHome
        val made = fresh
        sliding = false; side = 0; next = null; fresh = false
        home.translationX = 0f; web.translationX = 0f; corners.translationX = 0f; stage.translationX = 0f
        if (there && (made || t in tabs.open)) show(t ?: tabs.add(), if (toHome) Way.PLAIN else Way.HELD)
        else { if (toHome) home.visibility = View.INVISIBLE else stage.away(); changed(tabs.active) }
    }

    // --- Pulled down at its top, the page is loaded again ---

    private var wished = false
    private val drop = Spring { y ->
        web.translationY = y; corners.translationY = y
        val s = (y / dp(64f)).coerceIn(0f, 1f)
        wish.alpha = s; wish.scaleX = .6f + .4f * s; wish.scaleY = wish.scaleX
        wish.translationY = top + y / 2 - dp(11f)
    }

    private fun pulled(down: Float, over: Boolean) {
        val most = dp(120f)
        val y = most * (1 - exp(-down / (most * 1.4f)))
        val enough = y > dp(64f)
        if (enough != wished) { wished = enough; wish.setImageDrawable(star(22, if (enough) Look.ACCENT else Look.SOFT)); if (enough) web.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK) }
        if (!over) { drop.put(y); return }
        if (enough) tabs.active.session?.reload()
        wished = false
        drop.run(0f) { wish.setImageDrawable(star(22, Look.SOFT)) }
    }

    override fun trail() { if (trail.isOpen) trail.settle(false) else { cards.close(); trail.fill(tabs); trail.toActive(tabs); trail.settle(true); shrink(false) } }

    override fun pull(up: Float, speed: Float?) {
        if (speed == null) {
            if (!trail.isOpen && trail.visibility != View.VISIBLE) { cards.close(); trail.fill(tabs); trail.toActive(tabs) }
            trail.at(up + dp(56f)) // its edge is where the finger is
        } else { trail.settle(up + dp(56f) + speed * .15f > trail.height * .35f, -speed); if (trail.isOpen) shrink(false) }
    }

    override fun opened(share: Float) {
        val other = cards.isOpen || (helm.mode == Helm.Mode.EDIT && !tabs.active.isHome) // dims for its own reasons
        if (!other) dim.animate().cancel()
        dim.tag = share > 0 || other
        dim.isClickable = share > 0 || other
        dim.visibility = if (share > 0 || other) View.VISIBLE else View.INVISIBLE
        if (!other) dim.alpha = share else if (dim.alpha < share) dim.alpha = share
        if (tabs.active.isHome && !sliding && helm.mode == Helm.Mode.SHOW) { home.animate().cancel(); home.alpha = 1 - share }
        if (share == 0f || share == 1f) bars()
    }

    override fun scrolled(tab: Tab, y: Int) {
        if (!isShown(tab)) return
        val d = y - lastY
        lastY = y
        if (!web.used) return // it goes back to where it was left
        if (d > 0 != moved > 0) moved = 0
        moved += d
        root.removeCallbacks(pictureSoon); root.postDelayed(pictureSoon, 700)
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
