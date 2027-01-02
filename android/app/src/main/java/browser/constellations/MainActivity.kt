package browser.constellations

import android.annotation.SuppressLint
import android.app.Activity
import android.app.PendingIntent
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Intent
import android.content.IntentSender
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
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoRuntime
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.WebResponse
import java.util.concurrent.Executors
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min

class MainActivity : Activity(), Pages.Ui, Helm.Actions, Trail.Actions {
    lateinit var tabs: Tabs
        private set
    lateinit var pages: Pages
        private set
    lateinit var root: FrameLayout
        private set
    private lateinit var home: Home
    private lateinit var behind: View
    private lateinit var wish: android.widget.ImageView
    private lateinit var web: Web
    private lateinit var stage: Stage
    private lateinit var dock: FrameLayout
    /** The page's round corners at its top. */
    private lateinit var corners: View
    /** The ground under a notice that the page keeps at its bottom (`foot.js`). */
    private lateinit var chin: View
    private lateinit var dim: View
    private lateinit var trail: Trail
    lateinit var sheets: Sheets
        private set
    lateinit var player: Player
        private set
    lateinit var cards: Cards
        private set
    lateinit var helm: Helm
        private set
    private lateinit var pill: Pill
    /** What goes on right now, above the bar. */
    private lateinit var now: LiveCard
    private lateinit var eye: android.widget.TextView
    lateinit var extensions: Extensions
        private set
    val vault get() = Engine.vault
    private lateinit var notice: LinearLayout
    private var top = 0
    private var bottom = 0
    /** What Android's own three buttons take; 0 with gestures. */
    private var keys = 0
    private var left = 0
    private var right = 0
    private var keyboard = 0
    private var full = false
    private var small = false
    private var lastY = 0
    private var moved = 0
    private var filePick: ((List<Uri>) -> Unit)? = null
    /** Waits for Android's passkey window. */
    private var passkey: GeckoResult<Intent>? = null
    private val save = Runnable { tabs.save() }

    override fun onCreate(saved: Bundle?) {
        super.onCreate(null) // the tabs keep themselves
        Engine.start(this)
        tabs = Engine.tabs
        pages = Pages(tabs, this)
        // A page kept from an earlier window of the app still talks to that one; it is opened anew from its state.
        tabs.open.forEach(pages::sleep)
        if (downloads == null) downloads = Downloads(this)
        downloads!!.watcher = ::downloaded
        dress()
        build()
        Engine.film = ::filmed
        Engine.read = ::reads
        Engine.shows = ::shows
        Engine.foot = { h, c, url -> tabs.active.let { if (!isDestroyed && !it.isHome && ours(url) && (it.foot != h || it.ground != c)) { it.foot = h; it.ground = c; place() } } }
        Now.told = { root.removeCallbacks(liven); root.post(liven) }
        downloads!!.also = { root.removeCallbacks(liven); root.post(liven) }
        Engine.runtime.activityDelegate = GeckoRuntime.ActivityDelegate(::openPasskeys)
        extensions = Extensions(this).also { it.start() }
        root.postDelayed({ if (!isDestroyed) Updates.begin(this) }, 1500)
        Shared.begin(this, tabs.book)
        Shared.watcher = ::arrivals
        root.postDelayed({ if (!isDestroyed && resumed) Updates.look(this, false) }, 20_000)
        if (saved != null || opened(intent) || !open(intent)) { show(tabs.active); if (saved == null) touched(intent) }
    }

    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); if (intent.action == Sound.PLAYER) Now.playing?.let { p -> if (p is PagePlay && p.tab in tabs.open) show(p.tab) else if (p is FilePlay) player.open(p) } else if (intent.action == Keep.DOWNLOADS) { closeAll(); if (player.inFront) downloadsPage() else if (sheets.top != "Downloads") { sheets.closeAll(); downloadsPage() } } else if (intent.action == Intent.ACTION_MAIN) begun = true else if (!touched(intent)) open(intent) }

    /** The app was opened by its own icon. */
    private var begun = false
    private var leftAt = 0L
    /** For those who want to begin with a new tab each time. Coming back within some minutes from another app is no beginning, nor is it one while a page plays. */
    private fun beginAnew() {
        val away = if (leftAt == 0L) 0 else android.os.SystemClock.elapsedRealtime() - leftAt
        // Choosing files for the private folder leaves it open, but not for long.
        if (away > 2 * 60_000 && sheets.has(SAFE)) { cards.close(); sheets.closeAll() }
        val now = begun && leftAt != 0L || away > 10 * 60_000
        begun = false; leftAt = 0
        if (!now || Prefs.startup != "New tab" || tabs.active.isHome || tabs.active.playing || player.isOpen || sheets.isOpen || cards.isOpen || helm.mode != Helm.Mode.SHOW) return
        show(tabs.here.find { it.isHome } ?: tabs.add(), Way.PLAIN)
    }

    /** The widget was tapped. */
    private fun touched(i: Intent): Boolean {
        if (i.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return false
        when (i.action) {
            Widget.TAB -> { closeAll(); show(tabs.open.find { !it.private && it.id == i.getIntExtra("tab", 0) } ?: tabs.active) }
            Widget.PAGE -> { closeAll(); when (i.getIntExtra("tab", 0)) { 0 -> marksPage(); 1 -> historyPage(); 2 -> downloadsPage(); else -> askPage() } }
            Widget.FRESH, Widget.HIDDEN -> {
                closeAll()
                val space = if (i.action == Widget.HIDDEN) PRIVATE else tabs.shown
                if (tabs.space != space) space(if (space == PRIVATE) PRIVATE else -1)
                // The keyboard only comes to a window that is in front already.
                if (root.hasWindowFocus()) fresh() else root.viewTreeObserver.addOnWindowFocusChangeListener(object : android.view.ViewTreeObserver.OnWindowFocusChangeListener {
                    override fun onWindowFocusChanged(has: Boolean) { if (has) { root.viewTreeObserver.removeOnWindowFocusChangeListener(this); root.post { if (!isDestroyed) fresh() } } }
                })
            }
            else -> return false
        }
        return true
    }

    /** Android hands the link that began the app over again when the app was renewed meanwhile. It was opened then: its tab, if there still is one, is shown. */
    private fun opened(i: Intent?): Boolean {
        val url = i?.takeIf { it.action == Intent.ACTION_VIEW }?.dataString ?: return false
        val by = "$taskId ${url.hashCode()}"
        val was = Prefs.begunBy == by
        Prefs.begunBy = by
        if (was || i.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return true
        // 0.0.10 kept no note of it: an address that is open already isn't opened twice at a start.
        show(tabs.open.filter { !it.private && it.url == url }.maxByOrNull { it.used } ?: return false)
        return true
    }

    /** An address from another app. False when there is none. */
    private fun open(i: Intent?): Boolean {
        val url = i?.takeIf { it.action == Intent.ACTION_VIEW }?.dataString ?: return false
        if (!Address.isWeb(url) || Address.host(url).isEmpty() || i.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return false
        closeAll()
        // A site on the home screen goes on where it was left, like an app.
        if (i.getBooleanExtra(Pin.PINNED, false)) tabs.open.filter { !it.private && !it.isHome && Pin.same(url, it.url) }.maxByOrNull { it.used }?.let { show(it); return true }
        // A link from another app never opens among private tabs.
        val t = if (tabs.active.isHome && !tabs.active.private) tabs.active else tabs.add(space = if (tabs.active.private) 0 else tabs.space)
        t.fromOutside = true
        t.guessed = false
        pages.load(t, url)
        show(t)
        return true
    }

    // --- Look ---

    /** Puts on the look of the space that is open. True when that changes something. */
    private fun dress(): Boolean {
        val hidden = tabs.space == PRIVATE
        val own = Prefs.spaces.getOrNull(tabs.space)
        val theme = own?.theme?.ifEmpty { null } ?: Prefs.theme
        val glass = Glass.look(this)
        val new = glass or Look.wear(theme, own?.accent?.ifEmpty { null } ?: if (theme == "Default") Prefs.accent else "", hidden)
        // Private tabs are not in Android's pictures of open apps, nor in screenshots.
        val secret = hidden || Prefs.hideInRecents
        window.setFlags(if (secret) android.view.WindowManager.LayoutParams.FLAG_SECURE else 0, android.view.WindowManager.LayoutParams.FLAG_SECURE)
        return new
    }

    /** While something secret is on the screen. */
    fun secret(on: Boolean) { if (on) window.addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE) else dress() }

    /** Draws everything anew in the present look; the page stays as it is. */
    private fun rebuild() {
        val open = trail.isOpen
        web.session?.let { web.releaseSession() }
        covered = null; kept = -1; pilled = false; small = false; full = false
        build()
        root.requestApplyInsets()
        show(tabs.active, Way.PLAIN)
        if (open) { trail.fill(tabs); trail.settle(true); shade(true) }
    }

    /** After a change in the settings. */
    fun restyle() { if (dress()) again() }
    private var repaint = false
    /** Once the app's own pages are closed, everything is drawn anew. */
    fun again() { if (sheets.isOpen || player.isOpen) repaint = true else rebuild() }
    /** What was asked for while a page or the player was open. */
    private fun renew() { if (repaint && !sheets.isOpen && !player.isOpen) { repaint = false; root.post { rebuild() } } }

    // --- Layout ---

    private fun build() {
        window.setDecorFitsSystemWindows(false)
        // Android 11 forgets `systemBarsBehavior` with every later change to the window, and then takes the first touch in full screen for itself. It goes by this old sign then.
        @Suppress("DEPRECATION") if (android.os.Build.VERSION.SDK_INT == 30) window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
        window.isNavigationBarContrastEnforced = false
        root = FrameLayout(this).apply { setBackgroundColor(Look.BG); clipChildren = false }
        behind = Sky(this, 40, 14, hollow = Look.private)
        home = Home(this, ::settings) { show(it) }.apply { visibility = View.INVISIBLE }
        wish = android.widget.ImageView(this).apply { setImageDrawable(star(22, Look.SOFT)); alpha = 0f; importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO }
        stage = Stage(this)
        dock = FrameLayout(this).apply { clipChildren = false; elevation = dp(16f) }
        web = Web(this, ::pulled).apply { coverUntilFirstPaint(Look.BG); isFocusable = true; isFocusableInTouchMode = true }
        @SuppressLint("ViewConstructor")
        class Corners : View(this) {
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
        corners = Corners()
        chin = View(this).apply { visibility = View.INVISIBLE; importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO }
        dim = View(this).apply { setBackgroundColor(0x80000000.toInt()); alpha = 0f; visibility = View.INVISIBLE; setOnClickListener { closeAll() }; importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO }
        trail = Trail(this, this)
        backdrop = Backdrop(web) { for (v in listOf(helm, cards, now, notice)) if (v.visibility == View.VISIBLE) v.background.invalidateSelf() }
        web.left = { root.removeCallbacks(frostAgain); root.postDelayed(frostAgain, 300) }
        helm = Helm(this, this) { backdrop }
        cards = Cards(this, helm, { backdrop }) { open, dark -> quiet(open); shade(open && dark || trail.isOpen); if (!open && helm.mode == Helm.Mode.EDIT) endTyping(); nowPlaying(); root.post { frost() } }
        sheets = Sheets(this) { open ->
            // Opened from the trail: it is not there any more once the page is left.
            if (open && trail.isOpen) trail.settle(false)
            // What lies behind is not read out either.
            for (v in listOf(web, home, helm, trail)) v.importantForAccessibility = if (open) View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS else View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
            renew(); if (!open && tabs.active.isHome) home.fill(tabs); bars(); place() }
        player = Player(this).apply { elevation = dp(15f) }
        pill = Pill(this, helm, { if (!morph.isRunning) morph.put(morph.at) }, ::deck) { shrink(false) }
        now = LiveCard(this, { backdrop }, ::deck)
        eye = text("", 13f, Look.WARN, 600).apply { gravity = Gravity.CENTER; setPadding(dp(14), 0, dp(16), 0); background = floating(dp(18f)); elevation = dp(20f); visibility = View.INVISIBLE; alpha = 0f; tag = false; setCompoundDrawablesWithIntrinsicBounds(Icon(context, Look.CAMERA, 16, Look.WARN), null, null, null); compoundDrawablePadding = dp(8) }
        pill.visibility = View.INVISIBLE
        notice = object : LinearLayout(this) { override fun dispatchTouchEvent(e: android.view.MotionEvent) = finds(tag != false, e) && super.dispatchTouchEvent(e) }.apply { gravity = Gravity.CENTER_VERTICAL; background = Pane(this, dp(20f)) { backdrop }; elevation = dp(12f); visibility = View.INVISIBLE; alpha = 0f; tag = false; setPadding(dp(18), 0, dp(8), 0) }
        root.addView(behind, -1, dp(80))
        root.addView(wish, FrameLayout.LayoutParams(dp(22), dp(22), Gravity.CENTER_HORIZONTAL))
        root.addView(web, FrameLayout.LayoutParams(-1, -1))
        root.addView(corners, FrameLayout.LayoutParams(-1, dp(16)))
        root.addView(chin, FrameLayout.LayoutParams(-1, 0, Gravity.BOTTOM))
        root.addView(home, -1, -1)
        root.addView(stage, -1, -1)
        root.addView(dim, -1, -1)
        root.addView(trail, FrameLayout.LayoutParams(-1, -1, Gravity.BOTTOM))
        root.addView(sheets, -1, -1)
        root.addView(player, -1, -1)
        root.addView(dock, -1, -1)
        dock.addView(cards, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        dock.addView(now, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        dock.addView(notice, FrameLayout.LayoutParams(-1, dp(56), Gravity.BOTTOM))
        dock.addView(helm, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        dock.addView(pill, FrameLayout.LayoutParams(-2, dp(48), Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL))
        root.addView(eye, FrameLayout.LayoutParams(-2, dp(36), Gravity.TOP or Gravity.CENTER_HORIZONTAL))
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
            top = bars.top; bottom = bars.bottom; keys = i.getInsets(WindowInsets.Type.tappableElement()).bottom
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
    /** The pill stands as low as Android's own line or buttons let it. */
    private val pillLow get() = (if (keys > 0) keys else max(dp(4), bottom - dp(12))) + if (pill.live != null) dp(8) else 0
    /** How much of the page's lower end lies under the bar, and under the pill alone. The engine keeps everything a page fixes to its bottom above that. */
    private val barRoom get() = under(0) - keys + dp(56 + 8)
    private val pillRoom get() = (pillLow - keys + pill.high.toInt() + dp(8)).coerceAtMost(barRoom)
    /** A page laid out over the whole height ends above the pill: what stands at its bottom is not fixed there, so nobody would lift it. Above the bar for someone who keeps the bar. */
    private val cut get() = if (tabs.active.isHome || tabs.active.foot != -1) 0 else if (listens) barRoom else pillRoom
    private val listens get() = getSystemService(android.view.accessibility.AccessibilityManager::class.java).isTouchExplorationEnabled
    private val typingInPage get() = keyboard > 0 && helm.mode == Helm.Mode.SHOW && !cards.isOpen && !trail.isOpen

    /** No room for suggestions above the bar. */
    private var cramped = false
    private var lastTyped = ""

    private fun place() {
        val w = root.width.takeIf { it > 0 } ?: resources.displayMetrics.widthPixels
        // On a wide screen the bar and its cards stay within a thumb's reach.
        val side = max(dp(12), (w - left - right - dp(560)) / 2)
        val under = under()
        val pageTop = if (full) 0 else top
        web.put { topMargin = pageTop; bottomMargin = if (full) 0 else if (typingInPage) keyboard else keys + cut; leftMargin = if (full) 0 else left; rightMargin = if (full) 0 else right }
        stage.page.set(if (full) 0f else left.toFloat(), pageTop.toFloat(), (w - if (full) 0 else right).toFloat(), (root.height - if (full) 0 else keys).toFloat())
        stage.corners(if (full) 0f else dp(16f))
        corners.put { topMargin = pageTop; leftMargin = left; rightMargin = right }
        home.setPadding(left, max(0, top - dp(40)), right, 0)
        for (v in listOf(helm, cards, notice, now)) v.put { leftMargin = left + side; rightMargin = right + side }
        helm.put { bottomMargin = under }
        val over = under + if (sheets.isOpen) 0 else dp(68)
        cards.put { bottomMargin = over; topMargin = top + dp(16) }
        val tight = root.height > 0 && root.height - top - dp(16) - over < dp(100)
        if (tight != cramped) { cramped = tight; if (helm.mode == Helm.Mode.EDIT && lastTyped.isNotBlank()) root.post { if (helm.mode == Helm.Mode.EDIT) typed(lastTyped) } }
        notice.put { bottomMargin = over }
        now.put { bottomMargin = over }
        player.room(left, top, right, bottom)
        sheets.room(left, top, right, max(keyboard, bottom) + dp(32))
        pill.put { bottomMargin = pillLow; leftMargin = left / 2; rightMargin = right / 2 } // the middle of the page, as the bar: on its side a phone has the camera at one end. Halves: a centred child is moved by the whole margin
        eye.put { topMargin = top + dp(8) }
        trail.put { height = minOf(dp(716) + bottom, max(dp(280), root.height - top - dp(16))); leftMargin = left + if (side > dp(12)) side - dp(12) else 0; rightMargin = right + if (side > dp(12)) side - dp(12) else 0 }
        trail.room(under + dp(68))
        bars()
    }

    /** What is seen of bar and pill, and how much room the page keeps free for them. */
    private fun bars() {
        val hidden = full || typingInPage || sheets.isOpen || player.isOpen
        val pillNow = small && !tabs.active.isHome && !trail.isOpen && !cards.isOpen && helm.mode == Helm.Mode.SHOW
        hiddenNow = hidden
        helm.appear(!hidden, dp(16f))
        val room = if (full || typingInPage || tabs.active.isHome) 0 else barRoom - cut
        if (room != kept) { kept = room; web.setDynamicToolbarMaxHeight(room) }
        lift()
        rest()
        if (pillNow != pilled) { pilled = pillNow; morph.run(if (pillNow) 1000f else 0f) } else if (!morph.isRunning) morph.put(morph.at)
        nowPlaying()
        frost()
    }

    private var backdrop: Backdrop? = null
    /** The glass shows what lies behind it now, and once more when that has come to rest. */
    private fun frost() {
        if (Glass.level == 0) return
        backdrop?.ask(under(listOf(helm, now, notice, cards)))
        root.removeCallbacks(frostAgain); root.postDelayed(frostAgain, 160)
    }
    private val frostAgain = Runnable { if (!isDestroyed) backdrop?.ask(under(listOf(helm, now, notice, cards))) }
    /** The part of the window that these views lie over, a little wider; null when no page is behind them. */
    private fun under(views: List<View>): android.graphics.Rect? {
        if (tabs.active.isHome || hiddenNow || web.visibility != View.VISIBLE || sheets.isOpen) return null
        val all = android.graphics.Rect(); val at = IntArray(2)
        for (v in views) if (v.visibility == View.VISIBLE || v === helm) { dock.getLocationInWindow(at); all.union(at[0] + v.left, at[1] + v.top, at[0] + v.right, at[1] + v.bottom + if (v === helm) dp(24) else 0) }
        all.inset(-dp(12), -dp(24))
        return all
    }

    private var hiddenNow = false
    private var pilled = false
    /** The bar draws together into the pill (1000) and back (0). */
    private val morph = Spring { v ->
        val s = (v / 1000).coerceIn(0f, 1f)
        val lower = (helm.layoutParams as FrameLayout.LayoutParams).bottomMargin + dp(28f) - (pill.layoutParams as FrameLayout.LayoutParams).bottomMargin - dp(24f)
        helm.shrink(s, pill.wide, pill.high, lower)
        pill.alpha = ((s - .5f) * 2).coerceAtLeast(0f)
        pill.visibility = if (s > .5f && !hiddenNow) View.VISIBLE else View.INVISIBLE
        if (s == 1f) hint()
        if (s == 0f || s == 1f) watched()
        lift()
    }

    /** Said once, when the first pill has stood for a moment. */
    private fun hint() {
        if (hinted || Prefs.note("deckhint").isNotEmpty()) { hinted = true; return }
        hinted = true
        root.postDelayed({ if (!isDestroyed && pill.visibility == View.VISIBLE && !cards.isOpen && notice.tag != true) { Prefs.note("deckhint", "1"); say("Hold this to see all it can do") } else hinted = false }, 1200)
    }
    private var hinted = false

    private var kept = -1
    private var lifted = 1

    /** What the page fixes to its bottom goes up and down with the bar; the engine moves it without laying the page out anew. */
    private fun lift() {
        val s = (morph.at / 1000).coerceIn(0f, 1f)
        val free = if (kept <= 0) 0 else (s * (barRoom - maxOf(pillRoom, cut))).toInt()
        if (-free != lifted) { lifted = -free; web.setVerticalClipping(-free) }
        // The ground under the pill goes on in the colour of what the page has there.
        val high = if (kept < 0 || full || typingInPage || tabs.active.isHome) 0 else if (tabs.active.foot == -1) cut else if (tabs.active.foot == -2 && tabs.active.ground >= 0) kept - free else 0
        chin.visibility = if (high > 0) View.VISIBLE else View.INVISIBLE
        if (high > 0) { chin.setBackgroundColor(if (tabs.active.ground >= 0) tabs.active.ground or 0xFF000000.toInt() else Look.BG); chin.translationY = (barRoom - high).toFloat(); if (chin.layoutParams.height != barRoom || (chin.layoutParams as FrameLayout.LayoutParams).bottomMargin != keys) chin.put { height = barRoom; bottomMargin = keys } }
    }

    /** While it fades, taps go to the page again. */
    private fun shade(on: Boolean) { dim.isClickable = on; dim.appear(on) }

    private fun shrink(on: Boolean) { if (small != on) { small = on; moved = 0; bars() } }

    /** Left alone over a page that is there, the bar draws together by itself. Only a tap on the pill brings it back. */
    private fun rest() { root.removeCallbacks(calm); if (!small && !tabs.active.isHome) root.postDelayed(calm, 4000) }
    private val calm: Runnable = Runnable {
        if (isDestroyed || small || tabs.active.isHome || hiddenNow || sliding || trail.isOpen || cards.isOpen || helm.mode != Helm.Mode.SHOW) return@Runnable // `bars` begins anew
        // It would slip away from someone who hears the screen instead of seeing it.
        if (listens) return@Runnable
        if (tabs.active.progress in 1..99) rest() else shrink(true)
    }

    // --- Tabs ---

    private enum class Way { FADE, HELD, PLAIN }

    /** `how`: HELD when the stage already shows the page. `old`: the tab whose page was there. */
    private fun show(t: Tab, how: Way = Way.FADE, old: Tab = tabs.active) {
        // Only the page whose video it plays may lie under it.
        if (player.isOpen && (t !== tabs.active || !player.of(t))) player.close()
        if (sheets.isOpen) sheets.closeAll()
        val before = tabs.active
        val fromHome = home.visibility == View.VISIBLE
        val there = web.session != null && web.session === t.session && web.visibility == View.VISIBLE && !t.isHome
        if (covered != null && covered !== t) { covered = null; stage.away() }
        if (web.session != null && web.session !== t.session) {
            web.session?.let { s -> Engine.runtime.webExtensionController.setTabActive(s, false); if (!before.playing && before.uses == 0) s.setActive(false); s.setFocused(false); s.setPriorityHint(GeckoSession.PRIORITY_DEFAULT) }
            web.releaseSession()
            backdrop?.forget()
        }
        if (full) { full = false; systemBars(true) }
        tabs.active = t
        t.news = false
        t.used = System.currentTimeMillis()
        small = false; lastY = 0; moved = 0
        if (dress()) { rebuild(); return }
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
                // A page that is in memory is there at once, one that slept shows its last picture until it has drawn itself.
                // Of a new one there is nothing to show yet, so nothing stands before it for long.
                root.postDelayed(giveUp, if (t.painted) 400 else if (t.picture != null) 5000 else 700)
                if (how == Way.FADE) stage.change(if (fromHome) null else old.picture, t) { if (covered === t) { changing = false; if (!sliding) home.visibility = View.INVISIBLE; uncover() } }
            }
            if (there || how != Way.FADE) home.visibility = View.INVISIBLE
            web.visibility = View.VISIBLE; corners.visibility = View.VISIBLE
            attach(s)
        }
        if (trail.isOpen) trail.settle(false)
        heardLast = null; askedAgain = 0
        if (!t.isHome) Engine.ask("film") { }
        place()
        liven()
        changed(t)
    }

    // --- What goes on: in the pill, and above the bar ---

    private var lives = emptyList<Live>()
    /** Sound from elsewhere that was seen here goes on being shown when it is stopped, until another tab is opened. */
    private var heardLast: Playing? = null
    private val liven = Runnable { liven() }
    private val pulse = object : Runnable { override fun run() { pill.tick(); now.tick(); deck?.tick(); if (lives.any { it.going } && resumed) root.postDelayed(this, 1000) } }

    private fun liven() {
        if (isDestroyed) return
        lives = goings()
        // The room above the bar follows, and the pill is as large as what it says.
        pill.state(lives.firstOrNull()); now.fill(lives.filter { it.kind != Live.Kind.SPEAKS }.take(2)); deck?.let(::refill)
        place()
        root.removeCallbacks(pulse); pulse.run()
    }

    /** What goes on stands above the bar, unless something else is there or the bar is a pill, which says it itself. */
    private fun nowPlaying() { now.appear(!hiddenNow && !pilled && !trail.isOpen && !cards.isOpen && helm.mode == Helm.Mode.SHOW && notice.tag != true && lives.any { it.kind != Live.Kind.SPEAKS }, dp(12f)); watched() }

    /** Everything that goes on, what matters most first. `all`: for the card, which also says what the pill only hints at. */
    private fun goings(all: Boolean = false): List<Live> {
        val t = tabs.active; val f = t.film; val p = Now.playing; val l = ArrayList<Live>()
        val turns = { on: Boolean -> if (on) Look.PAUSE to "Pause" else Look.PLAY to "Play" }
        fun around(next: Boolean, before: Boolean, far: Boolean, go: (Int) -> Unit, skip: (Int) -> Unit) = listOfNotNull(
            Act(Look.PREVIOUS, "Previous") { go(-1) }.takeIf { before }, Act(Look.BACK10, "Back 10 seconds") { skip(-10) }.takeIf { far },
            Act(Look.ON10, "On 10 seconds") { skip(10) }.takeIf { far }, Act(Look.NEXT, "Next") { go(1) }.takeIf { next })
        // First, and never left out: somebody is being seen or heard.
        for (u in tabs.open.filter { it.uses != 0 }) l += Live(u.id to "uses", using(u), if (u.private) "A private tab" else Address.site(u.url), true, null, { -1f }, Look.HALT, "Stop ${using(u).lowercase().substringBefore(" in use").let { "the $it" }}", { halt(u) },
            kind = Live.Kind.USES, open = if (u !== t && u in tabs.open) ({ show(u) }) else null)
        if (f != null && !f.ended && !t.isHome) {
            val (sign, does) = turns(f.going)
            val note = listOf(Address.site(t.url), if (f.live) "Live" else if (f.length > 0) clock(f.length) else "").filter { it.isNotEmpty() }.joinToString("  ")
            val m = t.media; val can = { what: Long -> m != null && t.offers and what != 0L }
            val acts = around(can(org.mozilla.geckoview.MediaSession.Feature.NEXT_TRACK), can(org.mozilla.geckoview.MediaSession.Feature.PREVIOUS_TRACK), !f.live && f.length > 0, { if (it > 0) m?.nextTrack() else m?.previousTrack() },
                { t.film?.let { now -> Engine.ask("player", "to" to "to", "value" to ((now.now + it * 1000L).coerceIn(0, now.length) / 1000.0)) { } } })
            l += Live(t, t.track.ifEmpty { t.name }, note, f.going, t.cover, { if (f.length > 0) f.now / f.length.toFloat() else -1f }, sign, does,
                { if (m != null) { if (f.going) m.pause() else m.play() } else Engine.ask("player", "to" to if (f.going) "pause" else "play") { } },
                if (f.guarded || f.live || Address.host(t.url).endsWith("youtube.com")) null else ({ films(t) }), { Engine.ask("player", "to" to "take") { } }, acts = acts, side = acts.find { it.sign == Look.NEXT })
        } else if (p != null && p.broken.isEmpty()) {
            if (p.going || p.waits) heardLast = p
            if (heardLast === p) {
                val (sign, does) = turns(p.going); val from = (p as? PagePlay)?.tab
                val acts = around(p.hasNext, p.hasPrevious, p.length > 0 && !p.live, { if (it > 0) p.next() else p.previous() }, { p.look(); p.seek((p.at + it * 1000L).coerceIn(0, p.length)) })
                l += Live(p, if (p.hidden) "Private" else p.title, if (p.hidden) "" else p.from, p.going, if (p.hidden) null else p.cover, { p.look(); if (p.length > 0) p.at / p.length.toFloat() else -1f }, sign, does, { p.turn() }, null,
                    if (from === t) null else if (from != null) ({ if (from in tabs.open) show(from) }) else ({ player.open(p) }), acts = acts, side = acts.find { it.sign == Look.NEXT })
            }
        }
        val busy = downloads!!.jobs.filter { it.running }
        if (busy.isNotEmpty()) {
            val one = busy.singleOrNull(); val known = busy.filter { it.size > 0 }
            // What is private is not named here either.
            l += Live(busy.map { it.id }, if (one == null) "${busy.size} downloads" else if (one.locked || one.private) "A private download" else one.name, "Downloading", busy.any { it.state == Downloads.State.RUNNING }, null,
                { if (known.isEmpty()) -1f else known.sumOf { it.done } / known.sumOf { it.size }.toFloat() }, Look.SAVE, "Show the download", { downloadsPage() }, null, { downloadsPage() }, kind = Live.Kind.LOADS)
        }
        if (!t.isHome) {
            val lang = t.foreign
            if (lang != null && (all || !t.passed && !t.translated)) { val name = java.util.Locale.forLanguageTag(lang).getDisplayLanguage(java.util.Locale.ENGLISH).ifEmpty { lang }
                l += if (t.translated) Live(t.id to "speaks", "Translated from $name", "", false, null, { -1f }, Look.GLOBE, "Show the original", { t.session?.sessionTranslation?.restoreOriginalPage() }, kind = Live.Kind.SPEAKS)
                else Live(t.id to "speaks", "This page is in $name", "", false, null, { -1f }, Look.GLOBE, "Translate the page", { translate(t) }, kind = Live.Kind.SPEAKS) }
            // In the pill it is a light around the site's name.
            if (all && t.read >= 0) l += Live(t.id to "reads", "Reading, ${(t.read * 100).toInt()} %", if (t.left > 1) "About ${t.left} minutes left" else if (t.read < .98f) "About a minute left" else "Read to the end", false, null, { t.read }, Look.PAGE, "", { }, kind = Live.Kind.READS)
        }
        // What stands still elsewhere comes after everything else.
        val first = l.count { it.kind == Live.Kind.USES }
        if (l.getOrNull(first)?.let { it.of is Playing && !it.going } == true) l.add(l.removeAt(first))
        return l
    }

    private fun using(t: Tab) = when (t.uses) { 1 -> "Camera in use"; 2 -> "Microphone in use"; else -> "Camera and microphone in use" }

    /** Ends what the page sees and hears. If it goes on all the same, only loading the page again helps, and that is asked first. */
    private fun halt(t: Tab) {
        Engine.ask("capture", "url" to t.url) { }
        root.postDelayed({
            if (isDestroyed || t.uses == 0 || t !in tabs.open) return@postDelayed
            cards.question("${using(t)} by ${if (t.private) "a private tab" else Address.site(t.url)}", "This page lets go of it only when it is loaded again. A call ends, and what you typed there is lost.", buttons = listOf("Cancel" to { }, "Load it again" to { t.session?.reload() }))
        }, 1500)
    }

    override fun uses(tab: Tab) { if (!isDestroyed) { liven(); watched() } }

    /** Where neither bar nor pill is to be seen (full screen, the player, a menu), a sign of its own says that the camera or the microphone is in use. */
    private fun watched() {
        val t = tabs.open.firstOrNull { it.uses != 0 }
        val said = now.tag == true || pill.visibility == View.VISIBLE
        if (t != null) { eye.text = using(t); eye.contentDescription = "${using(t)}. Stop"; eye.setOnClickListener { cards.question(using(t), if (t.private) "A private tab uses it." else "${Address.site(t.url)} uses it.", buttons = listOf("Go on" to { }, "Stop" to { halt(t) })) } }
        eye.appear(t != null && !said, -dp(8f)); eye.isClickable = eye.tag == true
    }

    private var deck: Deck? = null
    override fun deck() {
        if (cards.isOpen) return
        val d = Deck(this) { cards.close(true); menu() }
        d.fill(goings(true)); deck = d
        cards.open(d) { deck = null }
    }

    private fun reads(share: Float, left: Int, url: String) {
        if (isDestroyed || tabs.active.isHome || url.substringBefore('#') != tabs.active.url.substringBefore('#')) return
        tabs.active.read = share; tabs.active.left = left
        pill.state(tabs.active); deck?.let { refill(it) }
    }

    /** The open card follows what goes on, and stays where it is while only numbers change. */
    private fun refill(d: Deck) { if (!cards.isOpen || d.parent == null) { deck = null; return }; if (d.fill(goings(true))) cards.open(d, update = true) { deck = null } }

    /** Whether a message is about the page in front, and not about the one that was there a moment ago. If not, it is asked for again. */
    private fun ours(url: String): Boolean {
        val same = url.substringBefore('#') == tabs.active.url.substringBefore('#')
        if (same) askedAgain = 0 else if (askedAgain < 5) { askedAgain++; root.postDelayed({ if (!isDestroyed && !tabs.active.isHome) Engine.ask("film") { } }, 400) }
        return same
    }
    private var askedAgain = 0

    /** What the page in front plays, told when it changes. */
    private fun shows(o: org.json.JSONObject, url: String) {
        if (isDestroyed || tabs.active.isHome || !ours(url)) return
        tabs.active.film = if (o.has("weight")) Film(o) else null
        liven()
    }

    private fun attach(s: GeckoSession) {
        if (web.session !== s) { web.coverUntilFirstPaint(Look.BG); web.setSession(s) }
        s.setActive(true); s.setFocused(true)
        s.setPriorityHint(GeckoSession.PRIORITY_HIGH) // the page in front is the last to go when memory is short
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
    override fun painted(tab: Tab, whole: Boolean) { if (isShown(tab)) frost(); if (tab === covered && whole) soon() }

    private val artist = Executors.newSingleThreadExecutor()

    /** Keeps how the page looks now, at half its size, for the next change of tabs. */
    private fun picture() {
        val t = tabs.active
        if (t.isHome || !t.painted || covered != null || full || keyboard > 0 || web.session == null || web.session !== t.session || web.translationX != 0f || web.translationY != 0f) return
        web.capturePixels().accept({ whole ->
            if (whole != null) artist.execute {
                val half = Bitmap.createScaledBitmap(whole, whole.width / 2, whole.height / 2, true)
                val kept = half.copy(Bitmap.Config.HARDWARE, false) ?: half
                root.post { if (t in tabs.open && !t.isHome) { t.picture = kept; tabs.open.filter { it.picture != null }.sortedByDescending { it.used }.drop(5).forEach { it.picture = null } } }
            }
        }, { })
    }
    private val pictureSoon = Runnable { picture() }
    override fun touched() { picture(); rest() }

    @Deprecated("Deprecated in Java")
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        // Left: what nobody sees is given back, so that Android need not end the whole app.
        if (level >= TRIM_MEMORY_UI_HIDDEN) { tabs.open.forEach { if (it !== tabs.active) it.picture = null }; Thumbs.forget() }
        if (level >= TRIM_MEMORY_BACKGROUND) { tabs.active.picture = null; pages.rest(0, tabs.active) }
    }

    override fun isShown(tab: Tab) = tab === tabs.active && !isDestroyed

    override fun changed(tab: Tab) {
        if (tab.pin != null && isShown(tab)) Signs.want(this, tab) { if (trail.isOpen) trail.fill(tabs); if (tabs.active.isHome) home.fill(tabs) }
        if (isShown(tab)) {
            mayFloat()
            helm.state(tab, tabs.here.size)
            if (!tab.isHome) pill.state(tab)
            if (tab.progress == 100) { root.removeCallbacks(pictureSoon); root.postDelayed(pictureSoon, 700); if (tab === covered && !tab.isHome && !ready) soon() }
        }
        if (trail.isOpen) trail.fill(tabs)
        root.removeCallbacks(save)
        root.postDelayed(save, 800)
    }

    override fun opened(tab: Tab, from: Tab) {
        // Shown once the engine has opened it, which is after this call, and for a PDF a little later still.
        var left = 40
        root.post(object : Runnable { override fun run() { when { tab !in tabs.open -> {}; isShown(from) && tab.session?.isOpen == true -> show(tab); isShown(from) && left-- > 0 -> root.postDelayed(this, 50); else -> changed(tabs.active) } } })
    }

    override fun wantsToClose(tab: Tab) { if (tab in tabs.open) shut(tab) }
    override fun lost(tab: Tab) { if (isShown(tab) && resumed) show(tab) }

    override fun shut(tab: Tab) {
        if (tab.pin != null) { rest(tab); return }
        val was = tab === tabs.active
        val keep = trail.isOpen
        val next = tabs.remove(tab)
        if (was) {
            if (web.session === tab.session && tab.session != null) web.releaseSession()
            tabs.active = next
        }
        pages.sleep(tab)
        Engine.left(tab.url)
        if (tab.private && tabs.open.none { it.private }) Talk.shut.clear()
        if (was) { show(next, old = tab); if (keep) { trail.fill(tabs); trail.settle(true); shade(true) } }
        changed(tabs.active)
        if (tabs.active.isHome) home.fill(tabs)
    }

    /** A pinned tab stays in the trail when it is closed, asleep at the address it was pinned with. */
    private fun rest(tab: Tab) {
        val was = tab === tabs.active
        if (was && web.session === tab.session && tab.session != null) web.releaseSession()
        pages.sleep(tab)
        tab.state = null; tab.picture = null; tab.url = tab.pin!!; tab.canBack = false
        val keep = trail.isOpen
        if (was) { show(tabs.here.filter { it !== tab }.maxByOrNull { if (it.pin != null && it.session == null) 0 else it.used } ?: tabs.add()); if (keep) { trail.fill(tabs); trail.settle(true); shade(true) } }
        changed(tabs.active)
    }

    override fun pick(tab: Tab) = show(tab)
    override fun fresh() { show(tabs.here.find { it.isHome } ?: tabs.add()); if (tabs.active.isHome) edit() }
    /** Another space, private tabs, or (-1) back from them. */
    override fun space(space: Int) {
        if (space == tabs.space) return
        val keep = trail.isOpen
        show(if (space < 0) tabs.back() else tabs.seen(space))
        if (keep) { trail.fill(tabs); trail.toActive(tabs); trail.settle(true); shade(true) }
    }
    override fun mute(tab: Tab) { tab.muted = !tab.muted; tab.media?.muteAudio(tab.muted); changed(tab) }

    override fun held(tab: Tab) {
        val col = cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
        fun item(icon: String, name: String, act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name) { cards.close(true); act() })
        if (!tab.isHome) {
            item(Look.PIN, if (tab.pin == null) "Pin" else "Unpin") { tab.pin = if (tab.pin == null) tab.url else null; tab.place = -1; tabs.settle(tab.space); pinned(tab) }
            item(Look.PLUS, "Duplicate") { val t = tabs.add(tab.url, tab); t.title = tab.title; t.state = tab.state; show(t) }
            if (tab.playing || tab.muted) item(if (tab.muted) Look.SOUND else Look.MUTE, if (tab.muted) "Sound on" else "Mute") { mute(tab) }
            item(Look.COPY, "Copy the address") { copy(tab.url) }
            if (!tab.private) for ((i, s) in Prefs.spaces.withIndex()) if (i != tab.space) item(Look.FORWARD, "Move to ${s.name}") { move(tab, i) }
        }
        val others = tabs.here.filter { it !== tab && it.pin == null }
        if (others.isNotEmpty()) item(Look.CLOSE, if (others.size == 1) "Close the other tab" else "Close the other ${others.size} tabs") { show(tab); others.forEach(::shut) }
        if (others.isNotEmpty() && tab.pin == null && !tab.isHome) item(Look.TRASH, "Close all ${others.size + 1} tabs") { shutAll() }
        if (tab.pin != null && tab.session != null) item(Look.CLOSE, "Close, keep it pinned") { shut(tab) }
        if (tab.pin != null) item(Look.TRASH, "Unpin and close") { shut(tab.also { tabs.unlink(it); it.pin = null }); pinned(tab) }
        if (col.childCount > 0) cards.open(col)
    }

    override fun placed() = changed(tabs.active)
    private fun pinned(tab: Tab) { Signs.tidy(this, tabs.open); changed(tab) }

    private fun move(tab: Tab, space: Int) {
        val was = tab === tabs.active
        tabs.unlink(tab)
        tab.parent = 0
        val next = if (was) tabs.here.filter { it !== tab }.maxByOrNull { it.used } ?: tabs.add() else null
        tab.space = space
        if (tab.pin != null) tabs.settle(space)
        if (next != null) show(next)
        changed(tabs.active)
        say("In ${Prefs.spaces[space].name} now", "Go there") { show(tab) }
    }
    /** Tabs from a computer that were not answered; asked again when the app comes back. */
    private val offered = HashSet<String>()
    private fun arrivals() {
        if (isDestroyed || !resumed || cards.isOpen || sheets.isOpen || trail.isOpen || full || player.isOpen || keyboard > 0 || helm.mode != Helm.Mode.SHOW) return
        Shared.asked?.let { (c, n) ->
            if (!offered.add("deletes $n")) return@let
            fun decide(delete: Boolean) { offered -= "deletes $n"; Shared.decide(delete) }
            return cards.question("Delete $n bookmarks?", "They were deleted on “${c.name}”.", buttons = listOf("Keep them everywhere" to { decide(false) }, "Delete them" to { decide(true) }))
        }
        val s = Shared.arrivals().firstOrNull { it.id !in offered } ?: return
        offered += s.id
        // It never lands among private tabs.
        fun add() = tabs.add(s.page.url, space = if (tabs.active.private) 0 else tabs.space).also { it.title = s.page.title }
        fun home() { if (tabs.active.isHome) home.fill(tabs) }
        if (tabs.active.isHome && !tabs.active.private) home.fill(tabs, coming = Tab(-1, url = s.page.url))
        arrival(s, keep = { add(); home(); changed(tabs.active); say("In your trail") }, open = { show(add()) }, later = ::home)
    }
    override fun onComputer(id: String) = tabsOn(id)

    override fun relight(closed: Closed) = show(tabs.relight(closed))
    override fun forget(closed: List<Closed>) { tabs.closed.removeAll(closed.toSet()); changed(tabs.active); trail.fill(tabs) }

    /** All tabs of this space but the pinned ones; of the private ones all. They can be brought back, except private ones. */
    override fun shutAll() {
        if (tabs.space == PRIVATE) tabs.here.forEach { it.pin = null }
        val gone = tabs.here.filter { it.pin == null }
        val was = tabs.active.url
        val had = tabs.closed.toSet()
        val private = tabs.space == PRIVATE
        val rest = if (private) tabs.back() else gone.find { it.isHome } ?: tabs.add()
        show(rest)
        gone.filter { it !== rest }.forEach(::shut)
        val shut = tabs.closed.filter { it !in had }
        val n = gone.count { !it.isHome }
        say("$n tabs closed", if (private) null else "Undo") {
            val back = shut.filter { it in tabs.closed }.reversed().map { c -> c.url to tabs.relight(c) }
            (back.find { it.first == was } ?: back.lastOrNull())?.let { show(it.second) }
        }
    }

    // --- The bar ---

    override fun back() { if (!goBack()) moveTaskToBack(true) }

    /** One step back: in the page, to the tab it came from, or to a new tab page. */
    private fun goBack(): Boolean {
        val t = tabs.active
        if (t.isHome) return false
        val from = tabs.open.find { it.id == t.parent }
        when {
            t.pin != null && !t.canBack -> { rest(t); return true }
            t.canBack && t.session != null -> t.session?.goBack()
            from != null -> shut(t)
            t.fromOutside -> { shut(t); return false }
            else -> { web.releaseSession(); pages.sleep(t); if (!t.private) tabs.closed.add(0, Closed(t.name, t.url, t.state, System.currentTimeMillis(), t.space)); val gone = t.url; t.pin = null; t.url = ""; t.title = ""; t.state = null; t.canBack = false; Engine.left(gone); show(t) }
        }
        return true
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        when {
            helm.mode != Helm.Mode.SHOW -> cancel()
            cards.isOpen -> cards.close()
            player.inFront -> player.back()
            sheets.isOpen -> sheets.back()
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
        offerCopied()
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
        if (player.isOpen) player.close()
        pages.load(t, url ?: Prefs.search(text))
        show(t)
    }

    /** Opens an address from one of the app's own pages. */
    fun visit(url: String, beside: Boolean = true) {
        val t = if (!beside || tabs.active.isHome) tabs.active else tabs.add()
        t.guessed = false
        pages.load(t, url)
        show(t)
    }

    private var asked = 0

    /** An address that was copied a moment ago opens with one tap. It is only read then: Android says when an app reads it. */
    private fun offerCopied() {
        if (android.os.Build.VERSION.SDK_INT < 31) return
        val board = getSystemService(ClipboardManager::class.java)
        val d = board.primaryClipDescription ?: return
        if (d.extras?.getBoolean("android.content.extra.IS_SENSITIVE") == true || System.currentTimeMillis() - d.timestamp > 600_000 || d.timestamp == copiedAt) return
        if (d.classificationStatus != ClipDescription.CLASSIFICATION_COMPLETE || d.getConfidenceScore(android.view.textclassifier.TextClassifier.TYPE_URL) < .8f) return
        val col = cards.column()
        col.addView(cards.item(Icon(this, Look.COPY, 20, Look.SOFT), "Open the address you copied") {
            copiedAt = d.timestamp
            val t = board.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString()?.trim().orEmpty()
            if (Address.of(t) != null) go(t) else { cancel(); say("That is not an address") }
        })
        cards.open(col, dim = !tabs.active.isHome, update = true) { if (helm.mode == Helm.Mode.EDIT) endTyping() }
    }
    private var copiedAt = 0L

    override fun typed(text: String) {
        val mine = ++asked; lastTyped = text
        if (text.isBlank() || text == tabs.active.url) { helm.offer("", null); cards.close(true); return }
        suggest(text, null)
        Engine.ask("calc", "text" to text) { a -> if (mine == asked && helm.mode == Helm.Mode.EDIT && !a.isNull("text")) suggest(text, a.optString("text") to a.optString("copy"))
            else if (mine == asked && a.optString("needs") == "rates") Rates.latest { r -> if (mine == asked) Engine.ask("calc", "text" to text, "rates" to r) { b -> if (mine == asked && helm.mode == Helm.Mode.EDIT && !b.isNull("text")) suggest(text, b.optString("text") to b.optString("copy"), b.optString("detail")) } }
        }
    }

    /** Lowest is nearest to the thumb: the search. */
    private fun suggest(text: String, answer: Pair<String, String>?, from: String = "") {
        val col = cards.column()
        val typed = Address.of(text)
        val open = tabs.here.filter { !it.isHome && it !== tabs.active && text.lowercase().trim() in "${it.name} ${it.url}".lowercase() }.take(2)
        for (m in tabs.book.marks(text).take(1)) if (open.none { it.url == m.url }) col.addView(cards.item(Icon(this, Look.BOOK, 20, Look.MUTED), m.title, Address.site(m.url)) { go(m.url) })
        for (v in tabs.book.suggest(text, 3).filter { v -> open.none { it.url == v.url } }.reversed()) col.addView(cards.item(Icon(this, Look.CLOCK, 20, Look.MUTED), v.title.ifBlank { Address.site(v.url) }, Address.site(v.url)) { go(v.url) })
        for (t in open) col.addView(cards.item(star(16, Look.SOFT), t.name, "Open tab") { endTyping(); cards.close(true); show(t) })
        if (answer != null) {
            val row = cards.item(null, "= ${answer.first}", "Copy", spoken = "Answer: ${answer.first}") { copy(answer.second); cancel() }
            (row.getChildAt(0) as android.widget.TextView).apply { textSize = 22f; setTextColor(Look.STRONG) }
            row.minimumHeight = dp(68)
            col.addView(row, 0)
            if (from.isNotEmpty()) col.addView(text(from, 12.5f, Look.MUTED).apply { setPadding(dp(18), 0, dp(18), dp(10)) }, 1)
        }
        val asks = if (Ai.on && typed == null) ({ endTyping(); cards.close(true); ask(text.trim()) }) else null
        helm.offer(text.trim(), asks.takeIf { cramped })
        if (cramped) return cards.close(true)
        if (asks != null) col.addView(cards.item(star(18), text.trim(), "Ask", act = asks))
        if (typed != null) col.addView(cards.item(Icon(this, Look.UP, 20, Look.SOFT), text.trim(), "Open") { go(text) })
        else col.addView(cards.item(Icon(this, Look.FIND, 20, Look.SOFT), text.trim(), "Search") { go(text) })
        cards.open(col, dim = !tabs.active.isHome, update = true, low = true) { if (helm.mode == Helm.Mode.EDIT) endTyping() }
    }

    // --- Sideways: the page goes with the finger, the next one comes behind it ---

    private var sliding = false
    private var side = 0
    private var next: Tab? = null
    private var fresh = false
    private val slide = Spring(step = ::slid)
    private val stride get() = root.width + dp(16f)
    private val nextIsHome get() = !tabs.active.isHome && (fresh || next?.isHome == true)

    private fun slid(x: Float) {
        if (tabs.active.isHome) home.translationX = x else { web.translationX = x; corners.translationX = x; chin.translationX = x }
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
            // On a busy phone the last way of the finger arrives together with its lifting; `dx` is 0 when Android took the touch away.
            if (dx != 0f && dx * -side > 0) slide.put(if (fresh || next != null) dx else dx * .2f)
            val go = (fresh || next != null) && (slide.at + speed * .15f) * -side > root.width * .35f
            if (go) { helm.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK); helm.state(next ?: Tab(0), tabs.here.size + if (fresh) 1 else 0) }
            slide.run(if (go) -side * stride else 0f, speed) { arrive(go) }
        }
    }

    private fun arrive(there: Boolean) {
        val t = if (fresh) null else next
        val toHome = nextIsHome
        val made = fresh
        sliding = false; side = 0; next = null; fresh = false
        home.translationX = 0f; web.translationX = 0f; corners.translationX = 0f; chin.translationX = 0f; stage.translationX = 0f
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
        frost()
        val d = y - lastY
        lastY = y
        if (!web.used) return // it goes back to where it was left
        if (d > 0 != moved > 0) moved = 0
        moved += d
        root.removeCallbacks(pictureSoon); root.postDelayed(pictureSoon, 700)
        if (kotlin.math.abs(moved) > dp(24)) shrink(true)
        if (!tab.passed && tab.foreign != null && y > root.height * 4 / 5) { tab.passed = true; liven() }
    }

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
            val film = cards.item(Icon(this, Look.SAVE, 20, Look.SOFT), "Download the video") { cards.close(true); films(t) }.apply { visibility = if (t.media != null) View.VISIBLE else View.GONE }
            Engine.ask("state", "url" to t.url) { a ->
                sw.on = !a.optBoolean("off")
                if (a.optInt("films") > 0) film.visibility = View.VISIBLE
                note.text = if (sw.on) "${a.optInt("count")} blocked" else "Off for this site"
                shields.contentDescription = "Shields ${if (sw.on) "on" else "off"}, ${note.text}"
            }
            fun item(icon: String, name: String, note: String = "", act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name, note) { cards.close(true); act() })
            if (t.media != null) item(Look.PLAY, "Play in the player") { Engine.ask("player", "to" to "take") { } }
            col.addView(film)
            t.foreign?.let { lang -> if (t.translated) item(Look.GLOBE, "Show the original") { t.session?.sessionTranslation?.restoreOriginalPage() } else item(Look.GLOBE, "Translate", java.util.Locale.forLanguageTag(lang).getDisplayLanguage(java.util.Locale.ENGLISH)) { translate(t) } }
            for ((name, act) in sendTo(t)) item(Look.SEND, name, act = act)
            item(Look.FIND, "Find in page") { searching = null; wanted = null; shrink(false); helm.begin(Helm.Mode.FIND, "", "Find in page") }
            if (t.readable) item(Look.PAGE, "Reading view") { read(t) }
            val mark = tabs.book.marked(t.url)
            item(Look.BOOK, if (mark == null) "Add to bookmarks" else "Edit the bookmark") { if (mark == null) { tabs.book.mark(t.url, t.title); say("In your bookmarks", "Change") { tabs.book.marked(t.url)?.let(::editMark) } } else editMark(mark) }
            item(Look.PAGE, "Save to Notes") { keepInNotes(t, "") }
            if (Ai.on) item(Look.STAR, "Ask about this page") { askAboutPage() }
            if (!t.private && Pin.possible(this)) item(Look.HOME, "Add to the home screen") { Pin.put(this, t) }
            item(Look.MORE, "More for this page") { tools(t) }
            col.addView(cards.line())
        } else col.setPadding(0, dp(6), 0, dp(6))
        val busy = downloads!!.jobs.filter { it.running }
        val share = busy.filter { it.size > 0 }.let { l -> if (l.isEmpty()) null else (l.sumOf { it.done } * 100 / l.sumOf { it.size }).coerceAtMost(100) }
        fun open(icon: String, name: String, note: String = "", act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name, note) { cards.close(true); act() })
        open(Look.SAVE, "Downloads", if (busy.isEmpty()) "" else share?.let { "$it%" } ?: "${busy.size} running") { downloadsPage() }
        if (Ai.on && t.isHome) open(Look.STAR, "Ask") { askPage() }
        open(Look.CLOCK, "History") { historyPage() }
        open(Look.BOOK, "Bookmarks") { marksPage() }
        open(Look.PEN, "Notes") { notesPage() }
        open(Look.TUNE, "Settings") { settings() }
        cards.open(col)
        bars()
    }

    override fun settings() = settingsPage()

    /** One of several, in a card. */
    fun choose(title: String, options: List<Pair<String, String>>, now: String, set: (String) -> Unit) {
        val col = cards.column()
        col.addView(text(title, 15f, Look.TEXT, 500).apply { setPadding(dp(18), dp(18), dp(18), dp(8)) })
        for ((key, name) in options) col.addView(cards.item(null, name, right = android.widget.ImageView(this).apply { setImageDrawable(star(14)); visibility = if (key == now) View.VISIBLE else View.INVISIBLE }, spoken = if (key == now) "$name, chosen" else name) { cards.close(true); if (key != now) set(key) })
        cards.open(col)
    }

    /** One search at a time: a new one while the page is still being counted gives "0 of 0". The latest wish comes next. */
    private var searching: Any? = null
    private var wanted: Pair<String, Boolean>? = null
    override fun find(text: String, back: Boolean) {
        val f = tabs.active.session?.finder ?: return
        if (text.isEmpty()) { searching = null; wanted = null; f.clear(); helm.matches(""); return }
        if (searching != null) { wanted = text to back; return }
        val me = Any(); searching = me
        f.setDisplayFlags(GeckoSession.FINDER_DISPLAY_HIGHLIGHT_ALL)
        fun done(r: GeckoSession.FinderResult?) {
            if (searching !== me) return
            searching = null
            if (helm.mode != Helm.Mode.FIND) { wanted = null; return }
            wanted?.let { (t, b) -> wanted = null; find(t, b); return }
            if (r != null) helm.matches(if (r.found) "${r.current} of ${if (r.total < 0) "many" else r.total}" else "None")
        }
        f.find(text, if (back) GeckoSession.FINDER_FIND_BACKWARDS else GeckoSession.FINDER_FIND_FORWARD).accept({ done(it) }, { done(null) })
    }

    override fun pressed(tab: Tab, element: GeckoSession.ContentDelegate.ContextElement) {
        if (!isShown(tab)) return
        val link = element.linkUri?.takeIf(Address::isWeb)
        val image = element.srcUri?.takeIf { element.type == GeckoSession.ContentDelegate.ContextElement.TYPE_IMAGE && Address.isWeb(it) }
        val main = link ?: image ?: return
        pressedCard(tab, link, image, element.linkText ?: element.altText ?: "")
    }

    /** What a page's link, picture or (`film`) video offers when it is held. */
    private fun pressedCard(tab: Tab, link: String?, image: String?, name: String, film: org.json.JSONObject? = null) {
        val main = link ?: image ?: ""
        val col = cards.column()
        if (film != null) {
            val long = (film.optDouble("length", 0.0).takeIf { it.isFinite() } ?: 0.0) * 1000
            col.addView(text(name.ifEmpty { tab.name }, 15f, Look.TEXT, 500).apply { setPadding(dp(18), dp(18), dp(18), 0) })
            col.addView(text(listOf("Video", if (film.optBoolean("live")) "Live" else if (long >= 1000) clock(long.toLong()) else "", Address.site(tab.url)).filter { it.isNotEmpty() }.joinToString("  "), 13f, Look.MUTED).apply { setPadding(dp(18), dp(4), dp(18), dp(8)) })
            fun item(icon: String, words: String, act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), words) { cards.close(true); act() })
            if (!film.optBoolean("guarded") && !film.optBoolean("live") && !Address.host(tab.url).endsWith("youtube.com")) item(Look.SAVE, "Download this video") { films(tab, true, name) }
            item(Look.FILL, "Full screen") { Engine.ask("player", "to" to "take", "value" to "held") { } }
            item(if (film.optBoolean("going")) Look.PAUSE else Look.PLAY, if (film.optBoolean("going")) "Pause" else "Play here") { Engine.ask("player", "to" to "turn", "value" to "held") { } }
            root.performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
            if (link == null) { cards.open(col); return }
            col.addView(cards.line())
        } else {
        col.addView(text(name.trim().ifEmpty { Address.site(main) }, 15f, Look.TEXT, 500).apply { setPadding(dp(18), dp(18), dp(18), 0) })
        col.addView(text(main, 13f, Look.MUTED).apply { setPadding(dp(18), dp(4), dp(18), dp(8)) })
        }
        fun beside(url: String, go: Boolean) { val t = tabs.add(url, tab); if (go) show(t) else { t.title = if (link != null) name.trim() else ""; changed(tab) } }
        if (link != null) {
            col.addView(cards.item(Icon(this, Look.PLUS, 20, Look.SOFT), "Open in a new tab") { cards.close(true); beside(link, false) })
            col.addView(cards.item(star(18, Look.SOFT), "Open and go there") { cards.close(true); beside(link, true) })
        }
        if (image != null) col.addView(cards.item(Icon(this, Look.PLUS, 20, Look.SOFT), "Open the picture") { cards.close(true); beside(image, true) })
        if (image != null) col.addView(cards.item(Icon(this, Look.SAVE, 20, Look.SOFT), "Save the picture") { cards.close(true); fetchFile(image, tab.url, false) })
        if (link != null) col.addView(cards.item(Icon(this, Look.SAVE, 20, Look.SOFT), "Download the link") { cards.close(true); fetchFile(link, tab.url) })
        if (link != null && !tab.private) col.addView(cards.item(Icon(this, Look.MOON, 20, Look.SOFT), "Open in a private tab") { cards.close(true); val t = tabs.add(link, space = PRIVATE); show(t) })
        col.addView(cards.item(Icon(this, Look.COPY, 20, Look.SOFT), "Copy the address") { cards.close(true); copy(main) })
        col.addView(cards.item(Icon(this, Look.SHARE, 20, Look.SOFT), "Share") { cards.close(true); share(main, null) })
        cards.open(col)
    }

    // --- Downloads and other apps ---

    /** Waiting for a film that the page itself downloads. */
    internal var awaited: Asked? = null

    override fun download(tab: Tab, response: WebResponse) {
        awaited?.takeIf { isShown(tab) }?.let { a ->
            awaited = null
            if (Address.isPage(response.headers.entries.find { it.key.equals("content-type", true) }?.value) || response.statusCode !in 200..299) { runCatching { response.body?.close() }; say("The site sent a page instead of the video") }
            else offer(response, tab.url, tab.private, called = a.film, once = true)
            return
        }
        // A tab that was only opened for the file has nothing to show, and goes again.
        val empty = tab.parent != 0 && tab.state == null && tab.title.isEmpty()
        if (!isShown(tab) && !(empty && tab.parent == tabs.active.id)) { runCatching { response.body?.close() }; return }
        if (empty) root.post { if (tab in tabs.open) { tab.url = ""; shut(tab) } }
        offer(response, if (empty) tabs.active.url else tab.url, tab.private)
        bars()
    }

    fun openFile(j: Downloads.Job) { j.file?.let { start(Intent(Intent.ACTION_VIEW).setDataAndType(it, j.type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)) } }

    fun start(i: Intent): Boolean = try { startActivity(i); true } catch (_: android.content.ActivityNotFoundException) { say("No app here can open this"); false } catch (_: SecurityException) { say("Android did not allow this"); false }

    override fun otherApp(tab: Tab, intent: Intent, fallback: String?) = cards.question("Open another app?", "${Address.site(tab.url)} wants to open ${intent.dataString?.take(200)}",
        buttons = listOf("Stay here" to { fallback?.let { pages.load(tab, it) } ?: Unit }, "Open" to { if (!start(intent)) fallback?.let { pages.load(tab, it) } }))

    private class Wish(val tab: Tab, val site: String, val wish: String, val note: String, val answer: (Boolean) -> Unit)
    private val wishes = ArrayDeque<Wish>()
    private var wishing = false

    /** A page that wants several things is asked about them one after the other. */
    override fun mayIt(tab: Tab, wish: String, note: String, answer: (Boolean) -> Unit) { if (wishes.size > 5) answer(false) else { wishes += Wish(tab, Address.site(tab.url), wish, note, answer); if (!wishing) nextWish() } }
    private fun nextWish() {
        val w = wishes.removeFirstOrNull() ?: run { wishing = false; return }
        wishing = true
        fun said(yes: Boolean) { w.answer(yes); root.post(::nextWish) }
        // It may have waited until another page was there.
        if (!isShown(w.tab) || Address.site(w.tab.url) != w.site) said(false)
        else cards.question("${w.site} wants to ${w.wish}", w.note, buttons = listOf("No" to { said(false) }, "Allow" to { said(true) })) { said(false) }
    }

    private var androidSays: ((Boolean) -> Unit)? = null
    override fun androidLets(rights: List<String>) = rights.all { checkSelfPermission(it) == android.content.pm.PackageManager.PERMISSION_GRANTED }
    override fun askAndroid(rights: List<String>, answer: (Boolean) -> Unit) {
        val missing = rights.filter { checkSelfPermission(it) != android.content.pm.PackageManager.PERMISSION_GRANTED }
        // The exact place is a wish; the rough one is enough.
        if (missing.isEmpty() || missing == listOf(android.Manifest.permission.ACCESS_FINE_LOCATION) && android.Manifest.permission.ACCESS_COARSE_LOCATION in rights) { answer(true); return }
        androidSays?.invoke(false)
        androidSays = answer
        requestPermissions(missing.toTypedArray(), 2)
    }
    override fun onRequestPermissionsResult(code: Int, asked: Array<out String>, given: IntArray) {
        val say = androidSays ?: return
        androidSays = null
        say(given.isNotEmpty() && asked.indices.all { given[it] == android.content.pm.PackageManager.PERMISSION_GRANTED || asked[it] == android.Manifest.permission.ACCESS_FINE_LOCATION && android.Manifest.permission.ACCESS_COARSE_LOCATION in asked })
    }

    fun share(words: String, title: String?) { start(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, words).putExtra(Intent.EXTRA_SUBJECT, title), null)) }

    fun copy(words: String, secret: Boolean = false) {
        val clip = ClipData.newPlainText("", words)
        clip.description.extras = PersistableBundle().apply { putBoolean(if (android.os.Build.VERSION.SDK_INT >= 33) ClipDescription.EXTRA_IS_SENSITIVE else "android.content.extra.IS_SENSITIVE", secret) }
        getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
        if (android.os.Build.VERSION.SDK_INT < 33) say("Copied") // newer Android says so by itself
    }
    fun hideKeyboard() { currentFocus?.let { getSystemService(android.view.inputmethod.InputMethodManager::class.java).hideSoftInputFromWindow(it.windowToken, 0); it.clearFocus() } }

    @Suppress("DEPRECATION")
    fun pickFiles(types: Array<String>, many: Boolean, done: (List<Uri>) -> Unit) {
        filePick?.invoke(emptyList())
        filePick = done
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(types.singleOrNull() ?: "*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many)
        if (types.size > 1) i.putExtra(Intent.EXTRA_MIME_TYPES, types)
        try { startActivityForResult(i, 1) } catch (_: android.content.ActivityNotFoundException) { filePick = null; done(emptyList()) }
    }

    /** Files of other apps only go with the owner's word, which Android asks for. */
    private var deleted: ((Boolean) -> Unit)? = null
    @Suppress("DEPRECATION")
    fun delete(old: List<Uri>, done: (Boolean) -> Unit) {
        val media = old.mapNotNull { u -> if (u.authority == android.provider.MediaStore.AUTHORITY) u else runCatching { android.provider.MediaStore.getMediaUri(this, u) }.getOrNull() }
        if (media.size < old.size) { done(false); return }
        try { deleted = done; startIntentSenderForResult(android.provider.MediaStore.createDeleteRequest(contentResolver, media).intentSender, 3, null, 0, 0, 0) } catch (_: Exception) { deleted = null; done(false) }
    }

    @Suppress("DEPRECATION")
    private fun openPasskeys(window: PendingIntent): GeckoResult<Intent> {
        passkey?.completeExceptionally(IllegalStateException("another request came"))
        val answer = GeckoResult<Intent>().also { passkey = it }
        try { startIntentSenderForResult(window.intentSender, 2, null, 0, 0, 0) } catch (e: IntentSender.SendIntentException) { passkey = null; answer.completeExceptionally(e) }
        return answer
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(code: Int, result: Int, data: Intent?) {
        if (code == 2) {
            val answer = passkey ?: return
            passkey = null
            if (result == RESULT_OK && data != null) answer.complete(data) else answer.completeExceptionally(IllegalStateException("cancelled"))
            return
        }
        if (code == 3) { deleted?.invoke(result == RESULT_OK); deleted = null; return }
        val done = filePick ?: return
        filePick = null
        val several = data?.clipData?.let { c -> (0 until c.itemCount).mapNotNull { c.getItemAt(it).uri } }
        done(if (result != RESULT_OK) emptyList() else several ?: listOfNotNull(data?.data))
    }

    private val hush = Runnable { notice.appear(false, dp(12f)); nowPlaying() }

    /** A message would lie on a card's buttons: it goes when a card comes, and one that comes meanwhile waits for the card. */
    private fun quiet(card: Boolean) { if (card) { if (notice.tag == true) { root.removeCallbacks(hush); hush.run() } } else waiting?.let { waiting = null; root.post(it) } }
    private var waiting: Runnable? = null

    /** A line above the bar that goes away by itself. */
    fun say(words: String, action: String? = null, does: () -> Unit = {}) {
        if (cards.isOpen) { waiting = Runnable { say(words, action, does) }; return }
        notice.removeAllViews()
        notice.addView(text(words, 14f), LinearLayout.LayoutParams(0, dp(56), 1f))
        if (action != null) notice.addView(text(action, 14f, Look.ACCENT, 500).apply { gravity = Gravity.CENTER; setPadding(dp(14), 0, dp(14), 0); background = press(null, dp(24f)); setOnClickListener { hush.run(); does() } }, -2, dp(48))
        notice.appear(true)
        nowPlaying()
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
        mayFloat()
        root.requestApplyInsets()
        bars()
    }

    private fun systemBars(on: Boolean) {
        window.insetsController?.run {
            systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (on) show(WindowInsets.Type.systemBars()) else hide(WindowInsets.Type.systemBars())
        }
    }

    /** Leaving the app while a video fills the screen: it goes on in a small window. */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (android.os.Build.VERSION.SDK_INT < 31 && mayFloatNow) float()
    }
    private fun small() = android.app.PictureInPictureParams.Builder().setAspectRatio((player.shape ?: tabs.active.shape ?: android.util.Rational(16, 9)).let { r -> if (r.toFloat() > 2.39f) android.util.Rational(239, 100) else if (r.toFloat() < .42f) android.util.Rational(42, 100) else r }).apply {
        if (android.os.Build.VERSION.SDK_INT >= 31) { setAutoEnterEnabled(mayFloatNow); setSourceRectHint(android.graphics.Rect().also((if (player.inFront) player else web)::getGlobalVisibleRect)) }
    }.build()
    /** Newer Android does it by itself when it knows beforehand. */
    private var floats = false
    fun mayFloat() { val now = mayFloatNow; if (android.os.Build.VERSION.SDK_INT >= 31 && now != floats) { floats = now; runCatching { setPictureInPictureParams(small()) } } }

    private val mayFloatNow get() = if (player.isOpen) player.floats else full && tabs.active.playing
    fun float() { runCatching { enterPictureInPictureMode(small()) }.onFailure { say("Android allows no small window here") } }
    override fun onPictureInPictureModeChanged(on: Boolean, c: android.content.res.Configuration) { super.onPictureInPictureModeChanged(on, c); player.small(on) }

    // --- What plays ---

    val isFull get() = full
    /** Our player lies over everything, or no longer does. */
    fun played(on: Boolean) {
        for (v in listOf(sheets, trail, home, web, helm)) v.importantForAccessibility = if (on || v !== sheets && sheets.isOpen) View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS else View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        // Two pictures of their own, the page's and the film's, would lie in each other's way.
        if (!tabs.active.isHome) web.visibility = if (on && !full) View.INVISIBLE else View.VISIBLE
        systemBars(!on && (!full || sheets.isOpen))
        mayFloat()
        bars()
        renew()
    }
    fun unfull(tab: Tab, whole: Boolean) { if (whole) tab.session?.exitFullScreen() else fullscreen(tab, false) }
    /** What the page's side of the player says. */
    private fun filmed(o: org.json.JSONObject) {
        if (isDestroyed) return
        val t = tabs.active
        val p = (Now.playing as? PagePlay)?.takeIf { it.tab === t }
        when {
            o.optBoolean("first") -> { val whole = full; if (!whole) fullscreen(t, true); val now = p ?: PagePlay(t); now.taken = true; player.open(now, whole); now.state(o) }
            o.has("subs") || o.has("text") || o.has("sizes") -> if (p?.taken == true) p.words(o)
            o.optBoolean("on") -> if (p?.taken == true) p.state(o)
            o.optBoolean("refused") -> { awaited = null; say("The site sent a page instead of the video") }
            o.has("held") -> if (!t.isHome && !player.isOpen) o.getJSONObject("held").let { h -> pressedCard(t, h.optString("link").takeIf(Address::isWeb), null, h.optString("name"), h) }
            o.optBoolean("none") -> say("There is no video here that can be played")
            else -> player.lost()
        }
    }
    override fun heard(tab: Tab, on: Boolean) {
        val p = (Now.playing as? PagePlay)?.takeIf { it.tab === tab }
        // Not told of by the page: its video is in a part that keeps to itself, or it is a sound.
        if (on && isShown(tab) && tab.film == null) root.postDelayed({ if (isShown(tab) && tab.film == null && tab.playing) Engine.ask("player", "to" to "look") { } }, 700)
        if (p != null) { if (!p.taken) p.state(on) } else if (on) PagePlay(tab).let { Now.begin(this, it); it.state(true) }
    }
    override fun onStop() {
        super.onStop()
        leftAt = android.os.SystemClock.elapsedRealtime()
        if (!isInPictureInPictureMode) { if (player.secret) player.close(); if (sheets.has(SAFE) && filePick == null) { cards.close(); sheets.closeAll() }; player.unseen(); if (!Prefs.playOn) (Now.playing as? PagePlay)?.pause() }
    }

    private var resumed = false
    /** The battery is saved, or not any more. */
    private val saving = object : android.content.BroadcastReceiver() { override fun onReceive(c: android.content.Context, i: Intent) { restyle() } }
    override fun onResume() { super.onResume(); registerReceiver(saving, android.content.IntentFilter(android.os.PowerManager.ACTION_POWER_SAVE_MODE_CHANGED)); restyle(); resumed = true; root.post(liven); beginAnew(); Updates.front = this; offered.clear(); tabs.save(); Shared.front(true); if (tabs.active.isHome) home.fill(tabs) else if (tabs.active.session == null) show(tabs.active) }
    override fun onPause() { super.onPause(); flushNotes(); unregisterReceiver(saving); resumed = false; if (Updates.front === this) Updates.front = null; if (if (Now.playing is FilePlay) !player.secret else Prefs.playOn) Sound.begin(this); root.removeCallbacks(save); tabs.save(); Widget.note(applicationContext, tabs); Shared.front(false) }
    override fun onDestroy() { if (player.isOpen) Now.watcher = {}; if (isFinishing) { if (Prefs.clearHistory) tabs.book.forgetSince(0); if (Prefs.clearSites) Engine.runtime.storageController.clearData(Engine.SITE_DATA) }; tabs.active.session?.let { if (web.session === it) web.releaseSession() }; super.onDestroy() }

    companion object {
        @SuppressLint("StaticFieldLeak") // holds the application's own helper only
        var downloads: Downloads? = null
    }
}
