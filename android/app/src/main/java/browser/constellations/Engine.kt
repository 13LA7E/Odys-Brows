package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import org.mozilla.geckoview.ContentBlocking
import org.mozilla.geckoview.GeckoPreferenceController
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoRuntime
import org.mozilla.geckoview.GeckoRuntimeSettings
import org.mozilla.geckoview.StorageController
import org.mozilla.geckoview.WebExtension

/** The engine (Mozilla's GeckoView) and the port to our own built-in extension: ad blocker and calculator. */
@SuppressLint("StaticFieldLeak") // holds the application's context only
object Engine {
    lateinit var runtime: GeckoRuntime
        private set
    lateinit var tabs: Tabs
        private set
    val vault by lazy { Vault(tabs.book) }
    private var port: WebExtension.Port? = null
    private val waiting = HashMap<Int, (JSONObject) -> Unit>()
    private var number = 0
    private val main = Handler(Looper.getMainLooper())
    /** Told how far a page's video is while our player is open on it. */
    var film: (JSONObject) -> Unit = {}
    /** Told what the page in front plays when that changes (empty: nothing), and how high its own bar at the lower edge is. */
    var shows: (JSONObject, String) -> Unit = { _, _ -> }
    var foot: (Int, Int, String) -> Unit = { _, _, _ -> }
    /** How far the article in front is read (below 0: it is none), and how many minutes are left. */
    var read: (Float, Int, String) -> Unit = { _, _, _ -> }
    /** Where our own extension's pages are: the warning before a dangerous site. */
    var base = ""
        private set
    val started get() = ::runtime.isInitialized
    private const val SHIELDS = "shields@constellations"

    fun start(c: Context) {
        if (::runtime.isInitialized) return
        val app = c.applicationContext
        Prefs.open(app)
        memory = app.getSystemService(android.app.ActivityManager::class.java)
        tabs = Tabs(app)
        val blocking = ContentBlocking.Settings.Builder()
            // Our own extension blocks trackers, so that the switch in the page menu holds for all of it
            // (the engine's exception for a site had no effect when tried). Its cookie walls stay.
            .antiTracking(ContentBlocking.AntiTracking.NONE)
            .cookieBehavior(ContentBlocking.CookieBehavior.ACCEPT_FIRST_PARTY_AND_ISOLATE_OTHERS)
            .queryParameterStrippingEnabled(Prefs.cleanLinks)
            .build()
        runtime = GeckoRuntime.create(app, GeckoRuntimeSettings.Builder()
            .contentBlocking(blocking)
            .globalPrivacyControlEnabled(true)
            .aboutConfigEnabled(false)
            .extensionsWebAPIEnabled(false)
            .remoteDebuggingEnabled(BuildConfig.DEBUG)
            .consoleOutput(BuildConfig.DEBUG)
            .allowInsecureConnections(if (Prefs.httpsOnly) GeckoRuntimeSettings.HTTPS_ONLY else GeckoRuntimeSettings.ALLOW_ALL)
            .loginAutofillEnabled(false) // nothing is filled in without you; see `Offers`
            .forceUserScalableEnabled(true)
            .build())
        // A process of its own for each website is a computer's luxury. Here, as in Firefox on phones, those have one that
        // you sign in to; the others share a few.
        runtime.settings.setWebContentIsolationStrategy(GeckoRuntimeSettings.STRATEGY_ISOLATE_HIGH_VALUE)
        own("dom.ipc.processCount", if (small) 2 else 3)
        // Whole pages kept alive for the way back: the last two instead of up to eight. Those before them are loaded again.
        own("browser.sessionhistory.max_total_viewers", 2)
        // Should the blocker's process have been ended too often, it comes back all the same: no page loads without it.
        runtime.webExtensionController.setExtensionProcessDelegate(object : org.mozilla.geckoview.WebExtensionController.ExtensionProcessDelegate { override fun onDisabledProcessSpawning() = runtime.webExtensionController.enableExtensionProcessSpawning() })
        apply()
        runtime.setAutocompleteStorageDelegate(Offers(vault))
        forget()
        runtime.webExtensionController.ensureBuiltIn("resource://android/assets/shields/", SHIELDS).accept({ ext ->
            ext?.setMessageDelegate(object : WebExtension.MessageDelegate {
                override fun onConnect(p: WebExtension.Port) {
                    // Only the extension's own background page. A script in a web page is refused.
                    if (p.sender.environmentType != WebExtension.MessageSender.ENV_TYPE_EXTENSION || p.sender.webExtension.id != SHIELDS) { p.disconnect(); return }
                    port = p
                    p.setDelegate(object : WebExtension.PortDelegate {
                        override fun onPortMessage(message: Any, from: WebExtension.Port) {
                            val m = message as? JSONObject ?: return
                            if (m.optBoolean("hello")) { base = m.optString("base"); tell() } else if (m.has("video")) film(m.getJSONObject("video")) else if (m.has("film")) shows(m.getJSONObject("film"), m.optString("url")) else if (m.has("foot")) foot(m.optInt("foot"), m.optInt("colour", -1), m.optString("url")) else if (m.has("read")) read(m.optDouble("read", -1.0).toFloat(), m.optInt("left"), m.optString("url")) else if (m.has("look")) m.getJSONObject("look").let { Prefs.readingSize = it.optInt("size", 1).coerceIn(0, 5); Prefs.readingLight = it.optBoolean("light") } else waiting.remove(m.optInt("id"))?.invoke(m)
                        }
                        override fun onDisconnect(gone: WebExtension.Port) { if (port === gone) port = null }
                    })
                }
            }, "shields")
        }, { e -> Log.e("Constellations", "The ad blocker did not start", e) })
    }

    private lateinit var memory: android.app.ActivityManager
    private fun memory() = android.app.ActivityManager.MemoryInfo().also(memory::getMemoryInfo)
    /** A phone with 6 GB or less. */
    private val small by lazy { memory().totalMem < 6_500_000_000 }
    /** How many pages stay in memory: few, and only the one in front when the phone has none left. */
    val awake get() = memory().let { m -> if (m.lowMemory) 1 else if (m.availMem < m.threshold * 3 || small) 2 else 3 }

    private var clean = true
    private val afterwards = ArrayList<() -> Unit>()
    fun whenClean(then: () -> Unit) { if (clean) then() else afterwards += then }

    /** What the owner wants gone when the app closes. Android ends apps without a word, so it is also done at the start. */
    private fun forget() {
        if (Prefs.clearHistory) tabs.book.forgetSince(0)
        val s = runtime.storageController
        val work = ArrayList<GeckoResult<Void>>()
        if (Prefs.clearSites) work += s.clearData(SITE_DATA) else for (site in Prefs.forgetSites) { work += s.clearDataFromBaseDomain(site, SITE_DATA); tabs.book.forgetSite(site) }
        if (work.isEmpty()) return
        clean = false
        val go = { if (!clean) { clean = true; afterwards.forEach { it() }; afterwards.clear() } }
        GeckoResult.allOf(work).accept({ go() }, { go() })
        main.postDelayed(go, 3000)
    }

    /** A site is told to be forgotten each time: gone with its last tab. */
    fun left(url: String) {
        val site = Prefs.forgetSites.find { val h = Address.host(url); h == it || h.endsWith(".$it") } ?: return
        if (tabs.open.any { val h = Address.host(it.url); h == site || h.endsWith(".$site") }) return
        runtime.storageController.clearDataFromBaseDomain(site, SITE_DATA)
        tabs.book.forgetSite(site)
    }

    /** Everything a site has put here. What it is allowed to do stays: that was the owner's answer. */
    const val SITE_DATA = StorageController.ClearFlags.COOKIES or StorageController.ClearFlags.DOM_STORAGES or StorageController.ClearFlags.ALL_CACHES or StorageController.ClearFlags.AUTH_SESSIONS

    /** Puts the settings into the engine. Those of a page itself (private, desktop site) are in `Pages`. */
    @androidx.annotation.OptIn(org.mozilla.geckoview.ExperimentalGeckoViewApi::class)
    fun apply() {
        val s = runtime.settings
        s.setGlobalPrivacyControl(Prefs.gpc)
        s.setAllowInsecureConnections(if (Prefs.httpsOnly) GeckoRuntimeSettings.HTTPS_ONLY else GeckoRuntimeSettings.ALLOW_ALL)
        s.setFingerprintingProtection(Prefs.fingerprints)
        s.setPreferredColorScheme(when (Prefs.pageColours) { "Light" -> GeckoRuntimeSettings.COLOR_SCHEME_LIGHT; "Dark" -> GeckoRuntimeSettings.COLOR_SCHEME_DARK; else -> GeckoRuntimeSettings.COLOR_SCHEME_SYSTEM })
        if (Prefs.textSize == 100) s.setAutomaticFontSizeAdjustment(true) else { s.setAutomaticFontSizeAdjustment(false); s.setFontSizeFactor(Prefs.textSize / 100f); s.setFontInflationEnabled(Prefs.textSize > 100) }
        s.contentBlocking.setQueryParameterStrippingEnabled(Prefs.cleanLinks)
        s.contentBlocking.setCookieBehavior(if (Prefs.blockThirdParty) ContentBlocking.CookieBehavior.ACCEPT_FIRST_PARTY else ContentBlocking.CookieBehavior.ACCEPT_FIRST_PARTY_AND_ISOLATE_OTHERS)
        when (Prefs.dns) {
            "Automatic" -> s.setTrustedRecursiveResolverMode(GeckoRuntimeSettings.TRR_MODE_OFF)
            "Off" -> s.setTrustedRecursiveResolverMode(GeckoRuntimeSettings.TRR_MODE_DISABLED)
            else -> { s.setTrustedRecursiveResolverUri(Prefs.DNS.getValue(Prefs.dns)); s.setTrustedRecursiveResolverMode(GeckoRuntimeSettings.TRR_MODE_ONLY) }
        }
        own("privacy.donottrackheader.enabled", Prefs.gpc)
        // Video calls then use only the address that the site sees anyway.
        own("media.peerconnection.ice.default_address_only", Prefs.hideLocalAddress)
        own("media.peerconnection.ice.no_host", Prefs.hideLocalAddress)
    }

    @androidx.annotation.OptIn(org.mozilla.geckoview.ExperimentalGeckoViewApi::class)
    private fun own(name: String, on: Boolean) = GeckoPreferenceController.setGeckoPref(name, on, GeckoPreferenceController.PREF_BRANCH_USER).accept({ }, { e -> Log.w("Constellations", "$name was not set", e) })
    @androidx.annotation.OptIn(org.mozilla.geckoview.ExperimentalGeckoViewApi::class)
    private fun own(name: String, n: Int) = GeckoPreferenceController.setGeckoPref(name, n, GeckoPreferenceController.PREF_BRANCH_USER).accept({ }, { e -> Log.w("Constellations", "$name was not set", e) })

    /** Hands Shields its settings. */
    fun tell(done: () -> Unit = {}) = ask("set", "settings" to JSONObject().put("shields", Prefs.shields).put("cookies", Prefs.hideCookieNotices).put("clean", Prefs.cleanLinks).put("warn", Prefs.warnDanger).put("own", Prefs.ownRules).put("player", Prefs.player).put("languages", JSONArray(languages()))) { done() }

    /** What the phone is set to, as two letters each. */
    fun languages(): List<String> = android.os.LocaleList.getDefault().let { l -> (0 until l.size()).map { l[it].language } }.distinct()

    /** Asks the extension. `answer` is not called when there is none in time. */
    fun ask(what: String, vararg more: Pair<String, Any>, wait: Long = 2000, answer: (JSONObject) -> Unit) {
        val p = port ?: return
        val id = ++number
        waiting[id] = answer
        main.postDelayed({ waiting.remove(id) }, wait)
        p.postMessage(JSONObject().put("id", id).put("ask", what).apply { more.forEach { put(it.first, it.second) } })
    }
}
