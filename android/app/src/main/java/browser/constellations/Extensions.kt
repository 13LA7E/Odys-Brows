package browser.constellations

import android.annotation.SuppressLint
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.widget.LinearLayout
import org.json.JSONObject
import org.mozilla.geckoview.AllowOrDeny
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoView
import org.mozilla.geckoview.WebExtension
import org.mozilla.geckoview.WebExtensionController

// Add-ons from Mozilla's store. The engine only takes those that Mozilla has signed.

/** What the browser does for installed extensions: asks before they get rights, shows their windows, opens their tabs. */
class Extensions(private val ui: MainActivity) : WebExtensionController.PromptDelegate, WebExtension.ActionDelegate, WebExtension.TabDelegate {
    /** Their buttons, by the extension's name. */
    val buttons = LinkedHashMap<String, Pair<WebExtension, WebExtension.Action>>()
    private val control get() = Engine.runtime.webExtensionController

    fun start() { control.promptDelegate = this; control.list().accept({ all -> all?.forEach(::tie) }, { }) }
    fun tie(x: WebExtension) { if (!x.isBuiltIn) { x.setActionDelegate(this); x.tabDelegate = this } }

    /** What it wants, in words. Those without a meaning for the owner are left out. */
    private fun rights(permissions: Array<String>, origins: Array<String>): String {
        val names = mapOf("bookmarks" to "Read and change bookmarks", "browsingData" to "Delete browsing data", "clipboardRead" to "Read the clipboard", "clipboardWrite" to "Write to the clipboard", "cookies" to "Read cookies", "downloads" to "Start downloads", "geolocation" to "Know where you are", "history" to "Read the history", "management" to "See other extensions", "nativeMessaging" to "Talk to other programs", "notifications" to "Show notifications", "privacy" to "Change privacy settings", "proxy" to "Send your traffic through another server", "tabs" to "See your open tabs", "webNavigation" to "See which pages you open", "webRequest" to "See what pages load", "declarativeNetRequest" to "Block parts of pages", "scripting" to "Change pages")
        val every = origins.any { it == "<all_urls>" || it.startsWith("*://*/") || it.startsWith("http://*/") || it.startsWith("https://*/") }
        return (listOfNotNull(if (every) "Read and change everything on all sites" else origins.takeIf { it.isNotEmpty() }?.let { "Read and change: " + it.take(6).joinToString(", ") { o -> o.substringAfter("://").removePrefix("*.").substringBefore('/') } }) + permissions.mapNotNull { names[it] }).distinct().joinToString("\n") { "• $it" }.ifEmpty { "It wants no special rights." }
    }

    override fun onInstallPromptRequest(extension: WebExtension, permissions: Array<String>, origins: Array<String>, data: Array<String>): GeckoResult<WebExtension.PermissionPromptResponse> {
        val r = GeckoResult<WebExtension.PermissionPromptResponse>()
        fun say(yes: Boolean) = r.complete(WebExtension.PermissionPromptResponse(yes, false, false))
        ui.cards.question("Add ${extension.metaData.name}?", rights(permissions, origins), buttons = listOf("Cancel" to { say(false) }, "Add" to { say(true) })) { say(false) }
        return r
    }
    private fun may(x: WebExtension, title: String, permissions: Array<String>, origins: Array<String>) = GeckoResult<AllowOrDeny>().also { r -> ui.cards.question("${x.metaData.name} $title", rights(permissions, origins), buttons = listOf("No" to { r.complete(AllowOrDeny.DENY) }, "Allow" to { r.complete(AllowOrDeny.ALLOW) })) { r.complete(AllowOrDeny.DENY) } }
    override fun onUpdatePrompt(extension: WebExtension, permissions: Array<String>, origins: Array<String>, data: Array<String>): GeckoResult<AllowOrDeny> = may(extension, "wants more in its new version", permissions, origins)
    override fun onOptionalPrompt(extension: WebExtension, permissions: Array<String>, origins: Array<String>, data: Array<String>): GeckoResult<AllowOrDeny> = may(extension, "asks for more", permissions, origins)

    override fun onBrowserAction(extension: WebExtension, session: GeckoSession?, action: WebExtension.Action) { if (session == null) buttons[extension.id] = extension to action }
    override fun onTogglePopup(extension: WebExtension, action: WebExtension.Action) = popup(extension)
    override fun onOpenPopup(extension: WebExtension, action: WebExtension.Action) = popup(extension)

    private fun popup(x: WebExtension): GeckoResult<GeckoSession> {
        val s = GeckoSession()
        lateinit var view: GeckoView
        ui.sheets.open(x.metaData.name ?: "Extension", { view.releaseSession(); s.close() }) {
            view = ui.inner(s) { s.open(Engine.runtime) }
            s.contentDelegate = object : GeckoSession.ContentDelegate { override fun onFirstContentfulPaint(session: GeckoSession) = view.placed(); override fun onCloseRequest(session: GeckoSession) { if (ui.sheets.top == (x.metaData.name ?: "Extension")) ui.sheets.back() } }
            addView(view, LinearLayout.LayoutParams(-1, 0, 1f))
        }
        // The engine tells it what to show right after this; it does so when it opens.
        return GeckoResult.fromValue(s)
    }

    override fun onNewTab(source: WebExtension, details: WebExtension.CreateTabDetails): GeckoResult<GeckoSession>? {
        val url = details.url ?: return null
        if (!Address.isWeb(url) && !url.startsWith(source.metaData.baseUrl)) return null
        val (tab, s) = ui.pages.extra(url)
        ui.opened(tab, ui.tabs.active)
        return GeckoResult.fromValue(s)
    }
    override fun onOpenOptionsPage(source: WebExtension) { source.metaData.optionsPageUrl?.let { options(source, it) } }
    fun options(x: WebExtension, url: String) { popup(x).accept { s -> s?.loadUri(url) } }
}

fun MainActivity.extensionsPage() = sheets.open("Extensions") {
    val control = Engine.runtime.webExtensionController
    words("From Mozilla’s store for Firefox on Android. An extension can see what you do in the browser: add only what you need. Shields already block ads and trackers.")
    val mine = part()
    control.list().accept({ all ->
        for (x in all.orEmpty().filter { !it.isBuiltIn }) {
            val m = x.metaData
            val r = mine.row(m.name ?: x.id, (if (m.enabled) m.version else "Off") + (m.description?.let { "\n${it.take(140)}" } ?: ""), act = {
                val col = cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
                fun item(icon: String, name: String, act: () -> Unit) = col.addView(cards.item(Icon(context, icon, 20, Look.SOFT), name) { cards.close(true); act() })
                extensions.buttons[x.id]?.takeIf { m.enabled }?.let { (_, a) -> item(Look.PUZZLE, "Open") { a.click() } }
                m.optionsPageUrl?.takeIf { m.enabled }?.let { u -> item(Look.TUNE, "Its settings") { extensions.options(x, u) } }
                item(Look.EYE, if (m.enabled) "Switch off" else "Switch on") { (if (m.enabled) control.disable(x, WebExtensionController.EnableSource.USER) else control.enable(x, WebExtensionController.EnableSource.USER)).accept({ if (sheets.top == "Extensions") sheets.refresh() }, { say("That did not work") }) }
                item(Look.MOON, if (m.allowedInPrivateBrowsing) "Not in private tabs" else "Also in private tabs") { control.setAllowedInPrivateBrowsing(x, !m.allowedInPrivateBrowsing).accept({ if (sheets.top == "Extensions") sheets.refresh() }, { say("That did not work") }) }
                item(Look.TRASH, "Remove") { extensions.buttons.remove(x.id); control.uninstall(x).accept({ if (sheets.top == "Extensions") sheets.refresh() }, { say("That did not work") }) }
                cards.open(col)
            }, icon = Icon(context, Look.PUZZLE, 20, if (m.enabled) Look.SOFT else Look.NODE))
            m.icon.getBitmap(dp(20)).accept({ b -> if (b != null) (r.getChildAt(0) as android.widget.ImageView).setImageDrawable(BitmapDrawable(resources, b) as Drawable) }, { })
        }
    }, { })
    group("Find more")
    lateinit var found: Sheet
    var typed = ""
    fun look() {
        found.removeAllViews(); found.words("Looking in the store…")
        val q = typed.trim()
        Net.aside({ JSONObject(Net.text("https://addons.mozilla.org/api/v5/addons/search/?app=android&type=extension&page_size=25&lang=en-US&sort=${if (q.isEmpty()) "users" else "relevance"}&q=${java.net.URLEncoder.encode(q, "UTF-8")}")).getJSONArray("results") }) { r ->
            if (q != typed.trim()) return@aside
            found.removeAllViews()
            val l = r.getOrNull() ?: return@aside Unit.also { found.words("The store can’t be reached now.") }
            fun words(o: JSONObject, k: String) = o.optJSONObject(k)?.let { n -> n.optString("en-US").ifEmpty { n.keys().asSequence().map { n.optString(it) }.firstOrNull { it.isNotEmpty() && it != "null" } } } ?: if (o.isNull(k)) "" else o.optString(k)
            for (i in 0 until l.length()) {
                val o = l.getJSONObject(i)
                val file = o.optJSONObject("current_version")?.optJSONObject("file")?.optString("url") ?: continue
                val name = Ai.plain(words(o, "name"))
                val star = o.optJSONObject("ratings")?.optDouble("average")?.takeIf { it > 0 }?.let { String.format(java.util.Locale.ENGLISH, "%.1f of 5", it) }
                val users = java.text.NumberFormat.getIntegerInstance(java.util.Locale.ENGLISH).format(o.optLong("average_daily_users"))
                found.row(name, listOfNotNull(star, "$users users", if (o.optJSONArray("promoted")?.length() ?: 0 > 0) "checked by Mozilla" else null).joinToString("  ") + "\n" + Ai.plain(words(o, "summary")).take(160), Icon(context, Look.PLUS, 20, Look.ACCENT), act = {
                    say("Fetching $name")
                    control.install(file, WebExtensionController.INSTALLATION_METHOD_MANAGER).accept({ x -> x?.let(extensions::tie); say("$name is added"); if (sheets.top == "Extensions") sheets.refresh() }, { e ->
                        val code = (e as? WebExtension.InstallException)?.code
                        say(when (code) { WebExtension.InstallException.ErrorCodes.ERROR_USER_CANCELED -> "Not added"; WebExtension.InstallException.ErrorCodes.ERROR_BLOCKLISTED -> "Mozilla has blocked this one"; WebExtension.InstallException.ErrorCodes.ERROR_INCOMPATIBLE -> "It does not work with this version"; else -> "It could not be added" })
                    })
                })
            }
            if (l.length() == 0) found.words("Nothing found.")
        }
    }
    val soon = Runnable { look() }
    field("", "Search the store", "") { typed = it; removeCallbacks(soon); postDelayed(soon, 500) }
    found = part()
    found.button("Show the most used") { look() }
}
