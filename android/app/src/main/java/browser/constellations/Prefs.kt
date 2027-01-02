package browser.constellations

import android.content.Context
import android.content.SharedPreferences
import org.json.JSONArray
import org.json.JSONObject
import kotlin.properties.ReadWriteProperty
import kotlin.reflect.KProperty

/** The settings, under the desktop's names (`app/shell/src/settings.rs`) where both have them. */
object Prefs {
    private lateinit var store: SharedPreferences
    fun open(c: Context) { if (!::store.isInitialized) store = c.applicationContext.getSharedPreferences("settings", Context.MODE_PRIVATE) }

    @Suppress("UNCHECKED_CAST")
    private class Kept<T : Any>(val key: String, val first: T, val allowed: List<T>? = null) : ReadWriteProperty<Prefs, T> {
        override fun getValue(thisRef: Prefs, property: KProperty<*>): T {
            val v = when (first) { is Boolean -> store.getBoolean(key, first); is Int -> store.getInt(key, first); is Set<*> -> store.getStringSet(key, first as Set<String>)!!.toSet(); else -> store.getString(key, first as String)!! } as T
            return if (allowed == null || v in allowed) v else first
        }
        override fun setValue(thisRef: Prefs, property: KProperty<*>, value: T) = store.edit().apply { when (value) { is Boolean -> putBoolean(key, value); is Int -> putInt(key, value); is Set<*> -> putStringSet(key, value as Set<String>); else -> putString(key, value as String) } }.apply()
    }

    val ENGINES = linkedMapOf(
        "DuckDuckGo" to "https://duckduckgo.com/?q=%s", "Google" to "https://www.google.com/search?q=%s", "Brave" to "https://search.brave.com/search?q=%s",
        "Bing" to "https://www.bing.com/search?q=%s", "Startpage" to "https://www.startpage.com/do/search?q=%s", "Ecosia" to "https://www.ecosia.org/search?q=%s")
    val DNS = linkedMapOf("Automatic" to "", "Cloudflare" to "https://cloudflare-dns.com/dns-query", "Quad9" to "https://dns.quad9.net/dns-query", "Mullvad" to "https://dns.mullvad.net/dns-query", "Off" to "")
    val ACCENTS = linkedMapOf("Sea" to 0xFF5AD0F0.toInt(), "Mint" to 0xFF6EE7B7.toInt(), "Lilac" to 0xFFB6A8FF.toInt(), "Amber" to 0xFFF2C46D.toInt(), "Rose" to 0xFFFF8FA3.toInt())

    // General
    var engine by Kept("searchEngine", "DuckDuckGo", ENGINES.keys.toList() + "Custom")
    var customEngine by Kept("customEngine", "")
    var startup by Kept("startup", "Restore tabs", listOf("Restore tabs", "New tab"))
    var translateTo by Kept("translateTo", "en")
    var textSize by Kept("textSize", 100)
    var desktopSites by Kept("desktopSites", setOf<String>())
    var updateCheck by Kept("autoUpdateCheck", true)
    var updateSelf by Kept("updateBySelf", true)
    var syncTabs by Kept("syncTabs", true)
    var syncMarks by Kept("syncBookmarks", true)
    var syncVisits by Kept("syncHistory", true)
    // Appearance
    var accent by Kept("accent", "Sea", ACCENTS.keys.toList())
    var theme by Kept("theme", "Default", listOf("Default") + Look.THEMES.keys)
    var stars by Kept("stars", "Still", listOf("Off", "Still", "Drifting"))
    var glass by Kept("glass", "Light", listOf("Full", "Light", "Off"))
    var pageColours by Kept("pageColours", "As the phone", listOf("As the phone", "Light", "Dark"))
    var showClock by Kept("showClock", true)
    var clock by Kept("clockFormat", "As the phone", listOf("As the phone", "24-hour", "12-hour"))
    var showGreeting by Kept("showGreeting", true)
    var greetingName by Kept("greetingName", "")
    var trailHint by Kept("showTrailHint", true)
    var wallpaperDim by Kept("wallpaperDim", 40)
    /** The task and the link the app was begun by, as a number. Not in a backup. */
    var begunBy by Kept("_begunBy", "")
    // Shields
    var shields by Kept("shieldsEnabled", true)
    var hideCookieNotices by Kept("hideCookieNotices", true)
    var warnDanger by Kept("warnDangerousSites", true)
    var cleanLinks by Kept("cleanLinks", true)
    var ownRules by Kept("ownRules", "")
    // Privacy
    var gpc by Kept("globalPrivacyControl", true)
    var httpsOnly by Kept("httpsOnly", false)
    var blockThirdParty by Kept("blockThirdPartyCookies", false)
    var hideLocalAddress by Kept("hideLocalAddress", false)
    var fingerprints by Kept("fingerprintProtection", false)
    var dns by Kept("secureDns", "Automatic", DNS.keys.toList())
    var clearHistory by Kept("clearHistoryOnExit", false)
    var clearSites by Kept("clearSiteDataOnExit", false)
    var forgetSites by Kept("forgetSites", setOf<String>())
    var hideInRecents by Kept("hideInRecents", false)
    // Playing
    /** Videos of pages that fill the screen get our buttons. */
    var player by Kept("ownPlayer", true)
    var playOn by Kept("playInBackground", true)
    // Downloads
    var sortFiles by Kept("sortFiles", "Newest", listOf("Newest", "Name", "Size"))
    var checkFiles by Kept("checkFiles", true)
    var sortDownloads by Kept("sortDownloads", false)
    var webpToJpg by Kept("webpToJpg", true)
    var wifiOnly by Kept("downloadWifiOnly", false)
    var connections by Kept("connections", 0)
    var speedLimit by Kept("downloadLimit", 0)
    var atOnce by Kept("downloadsAtOnce", 0)
    // Passwords
    var savePasswords by Kept("offerSavePasswords", true)
    var neverSave by Kept("neverSave", setOf<String>())
    var fillPasswords by Kept("autofillPasswords", true)
    // Reading
    /** Which of the reading view's six sizes. */
    var readingSize by Kept("readingSize", 1)
    var readingLight by Kept("readingLight", false)
    // AI
    var aiProvider by Kept("aiProvider", "none", listOf("none", "local", "cloud", "odysseus"))
    var aiUrl by Kept("aiUrl", "")
    var aiModel by Kept("aiModel", "")
    var aiTools by Kept("aiTools", true)

    private var spacesText by Kept("spaces", "")
    class Space(var name: String, var accent: String, var theme: String)
    var spaces: List<Space>
        get() {
            val a = runCatching { JSONArray(spacesText) }.getOrNull()
            return listOf("Home", "Work", "Personal").mapIndexed { i, n -> a?.optJSONObject(i)?.let { Space(it.optString("name").ifBlank { n }, it.optString("accent"), it.optString("theme")) } ?: Space(n, "", "") }
        }
        set(v) { spacesText = JSONArray(v.map { JSONObject().put("name", it.name).put("accent", it.accent).put("theme", it.theme) }).toString() }

    /** Which settings go into a backup file: all but where the app itself keeps things. */
    fun all(): Map<String, *> = store.all.filterKeys { !it.startsWith("_") }
    fun put(o: JSONObject) {
        val e = store.edit()
        for (k in o.keys()) when (val v = o.get(k)) { is Boolean -> e.putBoolean(k, v); is Int -> e.putInt(k, v); is String -> e.putString(k, v); is JSONArray -> e.putStringSet(k, (0 until v.length()).map { v.optString(it) }.toSet()) }
        e.apply()
    }

    fun note(key: String) = store.getString("_$key", "")!!
    fun note(key: String, value: String) = store.edit().putString("_$key", value).apply()

    fun search(words: String): String {
        val template = if (engine == "Custom" && validEngine(customEngine)) customEngine else ENGINES[engine] ?: ENGINES.values.first()
        val w = java.net.URLEncoder.encode(words.trim(), "UTF-8")
        return template.replace("%s", w).replace("{query}", w)
    }
    fun validEngine(url: String) = Address.isWeb(url) && ("%s" in url || "{query}" in url) && url.length <= 400 && url.none { it < ' ' }
}
