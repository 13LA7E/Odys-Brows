package browser.constellations

import org.mozilla.geckoview.GeckoSession.PermissionDelegate
import org.mozilla.geckoview.GeckoSession.PermissionDelegate.ContentPermission
import java.text.NumberFormat
import java.util.Locale

// The settings, in the desktop's sections and mostly in its words (`ui/settings.js`).

/** What is typed in the search of the settings. It stays while something found is changed. */
private var sought = ""

/** What people call a thing that has another name here. */
private val ALSO = mapOf("Glass" to "blur transparency frosted", "Theme" to "dark light black mode", "Text size of pages" to "zoom bigger font letters", "Encrypted name lookups" to "dns", "Accent" to "colour color",
    "Cookies and site data" to "delete clear", "Hide in the list of open apps" to "screenshot recents", "When you open the app" to "startup restore session", "A picture of your own" to "wallpaper background image",
    "Another picture" to "wallpaper background image", "Clean links" to "tracking parameters utm", "Shields" to "ad blocker adblock", "Backup" to "export import restore", "Passwords" to "login sign in autofill", "Your devices" to "sync pair computer",
    "AI and Odysseus" to "assistant model chat key", "Extensions" to "add-ons addons plugins", "Sites" to "permissions location camera microphone", "Privacy" to "cookies history", "Downloads" to "files wifi")

fun MainActivity.settingsPage() { sought = ""; sheets.open("Settings") { settings(this@settingsPage) } }

private fun Sheet.settings(ui: MainActivity) {
    val look = field("", "Search settings", sought) { }
    look.imeOptions = android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH
    look.setOnEditorActionListener { _, _, _ -> ui.hideKeyboard(); true }
    val list = part()
    // Filled the first time something is looked for. Pages that ask for a fingerprint or the network are found by name only.
    val pages by lazy { SECTIONS.filter { it.name in listOf("General", "Appearance", "Downloads", "Shields", "Privacy") }.associate { s -> s.name to sheets.peek { s.open(ui) }.lines.toList() } }
    fun show() {
        list.removeAllViews(); list.lines.clear()
        val words = sought.lowercase().split(' ').filter { it.isNotEmpty() }
        if (words.isEmpty()) {
            for (s in SECTIONS) { if (s.group.isNotEmpty()) list.group(s.group); list.link(s.name, s.note, s.icon) { s.open(ui) } }
            return
        }
        fun near(name: String, rest: String): Int {
            val names = "$name ${ALSO[name] ?: ""}".lowercase(); val all = "$names ${rest.lowercase()}"
            if (!words.all { it in all }) return -1
            val parts = names.split(Regex("[^\\p{L}\\p{N}]+"))
            return words.minOf { w -> if (parts.any { it == w || it == w + "s" }) 2 else if (parts.any { it.startsWith(w) }) 1 else 0 }
        }
        val found = SECTIONS.mapNotNull { s ->
            val lines = pages[s.name].orEmpty().map { it to near(it.name, "${it.note} ${it.group} ${s.name}") }.filter { it.second >= 0 }.sortedByDescending { it.second }
            val own = near(s.name, s.note)
            if (lines.isEmpty() && own < 0) null else Triple(s, lines.map { it.first }, maxOf(own, lines.firstOrNull()?.second ?: 0))
        }.sortedByDescending { it.third }
        if (found.isEmpty()) list.words("No setting has that in it. Try one word, such as stars or cookies.")
        for ((s, lines, _) in found) {
            list.link(s.name, if (lines.isEmpty()) s.note else "", s.icon) { ui.hideKeyboard(); s.open(ui) }
            for (l in lines) for (v in l.views) { val p = v.layoutParams; (v.parent as? android.view.ViewGroup)?.removeView(v); list.addView(v, p) }
        }
        list.announceForAccessibility(if (found.isEmpty()) "Nothing found" else "${found.sumOf { maxOf(1, it.second.size) }} found")
    }
    look.addTextChangedListener(object : android.text.TextWatcher {
        override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, n: Int) = Unit
        override fun onTextChanged(s: CharSequence?, a: Int, b: Int, n: Int) = Unit
        override fun afterTextChanged(s: android.text.Editable) { sought = s.toString().take(80); show() }
    })
    show()
}

private class Section(val name: String, val note: String, val icon: String, val group: String = "", val open: MainActivity.() -> Unit)
private val SECTIONS = listOf(
    Section("General", "Search engine, startup, translation, text size", Look.TUNE) { general() },
    Section("Appearance", "Colours, sky, spaces, new tab", Look.STAR) { appearance() },
    Section("Downloads", "Checks, speed, folders", Look.SAVE) { downloadSettings() },
    Section("Shields", "Ads, trackers, cookie banners, dangerous sites", Look.SHIELD, "Protection") { shieldsPage() },
    Section("Privacy", "Cookies, encryption, what is forgotten", Look.EYE) { privacy() },
    Section("Sites", "What each site may do", Look.GLOBE) { sites() },
    Section("Passwords", "Saved on this phone, behind your fingerprint", Look.KEY) { passwordsPage() },
    Section("AI and Odysseus", "Optional. Your own model, a key, or your server", Look.CHAT, "More") { aiSettings() },
    Section("Extensions", "Add-ons from Mozilla’s store", Look.PUZZLE) { extensionsPage() },
    Section("Your devices", "Connect this phone with your computer", Look.LAPTOP) { devicesPage() },
    Section("Backup", "Everything in one encrypted file", Look.LOCK) { backupPage() },
    Section("About", BuildConfig.VERSION_NAME, Look.INFO) { aboutPage() },
)

private fun MainActivity.general() = sheets.open("General") {
    choice("Search engine", "Used when you type words into the bar.", Prefs.ENGINES.keys + "Custom", Prefs.engine) { Prefs.engine = it }
    if (Prefs.engine == "Custom") {
        field("Custom search", "https://example.com/search?q=%s", Prefs.customEngine) { Prefs.customEngine = it.trim() }
        words("Put %s where the search words go. Until that is right, DuckDuckGo is used.", 13f)
    }
    choice("When you open the app", "The page you left, or a new tab each time. Your open tabs stay in the trail either way.", listOf("Restore tabs" to "The page you left", "New tab" to "A new tab"), Prefs.startup) { Prefs.startup = it }
    choice("Translate pages to", "It happens on this phone; the page’s text is not sent anywhere. A language is downloaded once, from Mozilla.", LANGUAGES, Prefs.translateTo) { Prefs.translateTo = it }
    choice("Text size of pages", "As the phone, or a size of your own.", listOf("100" to "As the phone", "85" to "85%", "110" to "110%", "125" to "125%", "150" to "150%", "175" to "175%", "200" to "200%"), Prefs.textSize.toString()) { Prefs.textSize = it.toInt(); Engine.apply(); tabs.active.session?.reload() }
    group("Videos")
    switch("Our own player", "When a video fills the screen it gets the same buttons on every site: speed, ten seconds back and on, light and sound by swiping. Sites whose player doesn’t allow it, such as Netflix, keep their own.", Prefs.player) { Prefs.player = it; Engine.tell() }
    switch("Go on when you leave the app", "Sound from a page plays on, with buttons on the lock screen.", Prefs.playOn) { Prefs.playOn = it }
    group("New versions")
    switch("Look for new versions", "Asks GitHub once a day.", Prefs.updateCheck) { Prefs.updateCheck = it; Updates.plan(context); sheets.refresh() }
    if (Prefs.updateCheck) switch("Install them by itself", "Fetched on Wi-Fi and installed while the phone lies unused. It waits while something plays or downloads, or private tabs are open.", Prefs.updateSelf) { Prefs.updateSelf = it; Updates.plan(context); sheets.refresh() }
    if (Prefs.updateCheck && Prefs.updateSelf && !Updates.allowed(context)) link("Allow it in Android", "Android has to allow Constellations once to install its new versions.") { Updates.askAndroid(this@general) }
    link("Make it your browser", "Android opens links with the app you choose there.") { start(android.content.Intent(android.provider.Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS)) }
}

/** What Mozilla's translator writes well enough to offer, by their two letters. */
val LANGUAGES = listOf("en", "ar", "bg", "bn", "ca", "cs", "da", "de", "el", "es", "et", "fa", "fi", "fr", "gu", "he", "hi", "hr", "hu", "id", "is", "it", "ja", "kn", "ko", "lt", "lv", "ml", "ms", "nl", "nb", "pl", "pt", "ro", "ru", "sk", "sl", "sq", "sr", "sv", "ta", "te", "tr", "uk", "vi", "zh")
    .map { it to Locale.forLanguageTag(it).getDisplayLanguage(Locale.ENGLISH) }.sortedBy { it.second }

private fun MainActivity.appearance() = sheets.open("Appearance") {
    fun look(set: () -> Unit) { set(); restyle(); sheets.refresh() }
    val card = LookCard(this@appearance)
    hold(card, dp(156))
    colours("Accent", if (Prefs.theme == "Default") "For the open tab, progress and switches." else "A theme brings its own; pick Default to use these.", Prefs.ACCENTS, Prefs.accent) { look { Prefs.accent = it } }
    choice("Theme", "", listOf("Default") + Look.THEMES.keys, Prefs.theme) { look { Prefs.theme = it } }
    choice("Glass", "The bar, cards and menus as frosted glass. Plain while the phone saves its battery.", listOf("Full", "Light", "Off"), Prefs.glass) { look { Prefs.glass = it } }
    choice("Stars", "How the sky behaves. Drifting uses a little more battery.", listOf("Off", "Still", "Drifting"), Prefs.stars) { Prefs.stars = it; again() }
    choice("Colours of web pages", "For sites that have a light and a dark version.", listOf("As the phone", "Light", "Dark"), Prefs.pageColours) { Prefs.pageColours = it; Engine.apply() }
    group("New tab")
    switch("Clock and date", "", Prefs.showClock) { Prefs.showClock = it; sheets.refresh() }
    if (Prefs.showClock) choice("Clock format", "", listOf("As the phone", "24-hour", "12-hour"), Prefs.clock) { Prefs.clock = it }
    switch("Greeting", "A good morning or evening above the clock.", Prefs.showGreeting) { Prefs.showGreeting = it; sheets.refresh() }
    if (Prefs.showGreeting) field("Your name", "Added to the greeting. Stays on this phone", Prefs.greetingName) { Prefs.greetingName = it.take(30); card.invalidate() }
    switch("Hint about the trail", "The short note about open tabs drawn as stars.", Prefs.trailHint) { Prefs.trailHint = it }
    link(if (Wallpaper.has(context)) "Another picture" else "A picture of your own", "Behind the new tab, instead of the sky.", Look.PICTURE) { pickFiles(arrayOf("image/*"), false) { f -> f.firstOrNull()?.let { uri -> Net.aside({ Wallpaper.set(applicationContext, uri) }) { r -> if (r.getOrDefault(false)) { again(); if (sheets.isOpen) sheets.refresh() } else say("That picture can’t be read") } } } }
    if (Wallpaper.has(context)) {
        choice("Dim the picture", "So that text stays easy to read.", listOf(0, 20, 40, 60, 80).map { "$it" to "$it%" }, "${Prefs.wallpaperDim}") { Prefs.wallpaperDim = it.toInt(); again() }
        link("Back to the sky", "", Look.TRASH) { Wallpaper.clear(context); again(); sheets.refresh() }
    }
    if (android.appwidget.AppWidgetManager.getInstance(context).isRequestPinAppWidgetSupported) {
        group("Home screen")
        link("Put the widget there", "Search from the home screen. Made taller, it shows your open tabs; never private ones.", Look.WINDOW) { if (!Widget.offer(context)) say("Your home screen can’t be asked. Hold a free spot on it and pick Widgets") }
    }
    group("Spaces")
    words("Each has its own tabs and can have its own look. Sign-ins, history and bookmarks are shared.")
    for ((i, s) in Prefs.spaces.withIndex()) link(s.name, listOf(s.accent, s.theme).filter { it.isNotEmpty() }.joinToString(", ").ifEmpty { "Looks like the browser" }) { space(i) }
}

private fun MainActivity.space(i: Int) = sheets.open("Space") {
    fun change(what: Prefs.Space.() -> Unit) { Prefs.spaces = Prefs.spaces.also { it[i].what() }; restyle() }
    val s = Prefs.spaces[i]
    field("Name", listOf("Home", "Work", "Personal")[i], s.name) { n -> change { name = n.trim().take(20) } }
    choice("Colour", "", listOf("" to "Same as the browser") + Prefs.ACCENTS.keys.map { it to it }, s.accent) { v -> change { accent = v } }
    choice("Theme", "", listOf("" to "Same as the browser") + (listOf("Default") + Look.THEMES.keys).map { it to it }, s.theme) { v -> change { theme = v } }
}

private fun MainActivity.shieldsPage() = sheets.open("Shields") {
    fun tell() = Engine.tell { tabs.active.session?.takeIf { it.isOpen && !tabs.active.isHome }?.reload() }
    switch("Shields", "Block ads, trackers and known harmful addresses.", Prefs.shields) { Prefs.shields = it; tell() }
    switch("Hide cookie banners", "It never agrees for you: where a site insists on an answer, its question stays.", Prefs.hideCookieNotices) { Prefs.hideCookieNotices = it; tell() }
    switch("Warn about dangerous sites", "A warning instead of sites reported for malware (URLhaus) or password theft (phishing-filter). Checked on this phone; no list knows every bad site.", Prefs.warnDanger) { Prefs.warnDanger = it; tell() }
    switch("Clean links", "Takes out the parts of addresses that only follow you, and skips the tracker that a link goes through.", Prefs.cleanLinks) { Prefs.cleanLinks = it; Engine.apply(); tell() }
    val lists = row("Filter lists", "…")
    val note = (lists.getChildAt(0) as android.widget.LinearLayout).getChildAt(1) as android.widget.TextView
    Engine.ask("state", "url" to "") { a ->
        val n = NumberFormat.getIntegerInstance(Locale.ENGLISH)
        note.text = if (a.optLong("newest") == 0L) "Being fetched now. Until then only the basic rules hold." else
            "The desktop browser’s: ${n.format(a.optInt("rules"))} rules, ${n.format(a.optInt("disguised"))} disguised trackers, ${a.optInt("scripts")} page scripts. Last refreshed ${android.text.format.DateUtils.getRelativeTimeSpanString(a.optLong("newest"))}. ${n.format(a.optInt("total"))} requests blocked so far. No blocker catches everything."
    }
    button("Refresh the lists now") { say("Fetching the lists"); Engine.ask("refresh", wait = 180_000) { a -> say(if (a.optInt("failed") == 0) "The lists are fresh" else "Some lists can’t be reached now"); if (sheets.top == "Shields") sheets.refresh() } }
    group("Your own rules")
    field("", "example.com##.banner", Prefs.ownRules, lines = 4) { Prefs.ownRules = it.take(100_000) }
    words("One rule on each line, as in uBlock Origin.", 13f)
    button("Use these rules") { hideKeyboard(); tell(); say("Your rules are used") }
    Engine.ask("off") { a ->
        val l = a.optJSONArray("sites") ?: return@ask
        if (l.length() > 0 && isAttachedToWindow) { group("Off for these sites"); for (i in 0 until l.length()) l.getString(i).let { site -> switch(site, "Shields are off here.", false) { on -> Engine.ask("switch", "url" to "https://$site/", "on" to on) { } } } }
    }
}

private fun MainActivity.privacy() = sheets.open("Privacy") {
    switch("Ask sites not to sell or share your data", "Sends Global Privacy Control and Do Not Track. Some places make sites follow it, many ignore it.", Prefs.gpc) { Prefs.gpc = it; Engine.apply() }
    switch("Only encrypted connections", "Asks before a page opens without https.", Prefs.httpsOnly) { Prefs.httpsOnly = it; Engine.apply() }
    switch("Block cookies of others", "Parts of a page that come from other sites get no cookies at all. Off, each site’s are kept apart from the next one’s. Some sign-ins break.", Prefs.blockThirdParty) { Prefs.blockThirdParty = it; Engine.apply() }
    switch("Make this phone harder to recognise", "Sites get rounded or made-up values for the screen, fonts and drawing. Can look odd or slow a few sites down.", Prefs.fingerprints) { Prefs.fingerprints = it; Engine.apply() }
    switch("Hide the address in your network", "Video calls then show only the address that sites see anyway.", Prefs.hideLocalAddress) { Prefs.hideLocalAddress = it; Engine.apply() }
    choice("Encrypted name lookups", "Who tells the browser where a site is. Automatic uses the phone’s own setting (Private DNS). With a provider, no other is asked.", listOf("Automatic", "Cloudflare", "Quad9", "Mullvad", "Off"), Prefs.dns) { Prefs.dns = it; Engine.apply() }
    switch("Hide in the list of open apps", "And no screenshots. Always so for private tabs.", Prefs.hideInRecents) { Prefs.hideInRecents = it; window.setFlags(if (it) android.view.WindowManager.LayoutParams.FLAG_SECURE else 0, android.view.WindowManager.LayoutParams.FLAG_SECURE) }
    group("Forgotten when you close the app")
    switch("History", "", Prefs.clearHistory) { Prefs.clearHistory = it; Shared.again() }
    switch("Cookies and site data", "You are signed out everywhere.", Prefs.clearSites) { Prefs.clearSites = it }
    words("Android can end an app without telling it. Then it happens at the next start, before the first page opens.", 13f)
    if (Prefs.forgetSites.isNotEmpty()) { group("Forgotten with their last tab"); for (site in Prefs.forgetSites.sorted()) switch(site, "", true) { on -> Prefs.forgetSites = if (on) Prefs.forgetSites + site else Prefs.forgetSites - site } }
    group("Now")
    button("Delete…") { deleteNow() }
}

private fun MainActivity.deleteNow() {
    val col = cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
    fun item(name: String, note: String, act: () -> Unit) = col.addView(cards.item(null, name, note) { cards.close(true); cards.question("Delete: $name?", "This can’t be undone.", buttons = listOf("Cancel" to {}, "Delete" to { act(); say("Deleted") })) })
    val too = if (Shared.visits && Link.computers().isNotEmpty()) "On your computers too" else ""
    item("History of the last hour", too) { tabs.book.forgetSince(System.currentTimeMillis() - 3_600_000) }
    item("All history", too) { tabs.book.forgetSince(0); tabs.closed.clear() }
    item("Cookies and site data", "Signs you out") { Engine.runtime.storageController.clearData(Engine.SITE_DATA) }
    item("Stored pictures and files", "Cache") { Engine.runtime.storageController.clearData(org.mozilla.geckoview.StorageController.ClearFlags.ALL_CACHES) }
    cards.open(col)
}

private val RIGHTS = mapOf(
    PermissionDelegate.PERMISSION_GEOLOCATION to "Knows where you are", PermissionDelegate.PERMISSION_MEDIA_KEY_SYSTEM_ACCESS to "Plays protected video", PermissionDelegate.PERMISSION_STORAGE_ACCESS to "Uses its cookies on other sites",
    PermissionDelegate.PERMISSION_LOCAL_NETWORK_ACCESS to "Reaches your network", PermissionDelegate.PERMISSION_LOCAL_DEVICE_ACCESS to "Reaches your devices", PermissionDelegate.PERMISSION_DESKTOP_NOTIFICATION to "Notifications")

private fun MainActivity.sites() = sheets.open("Sites") {
    words("Sites have to ask for your place, protected video and access to your network. The answers are kept here. Camera and microphone are asked for each time. Sites can’t send notifications.")
    val list = part()
    Engine.runtime.storageController.allPermissions.accept({ all ->
        val known = all.orEmpty().filter { it.permission in RIGHTS && !it.privateMode && it.value != ContentPermission.VALUE_PROMPT }
        if (known.isEmpty()) list.words("No site has asked so far.")
        for ((site, its) in known.groupBy { Address.site(it.uri) }.toSortedMap()) { list.group(site); for (p in its) list.switch(RIGHTS.getValue(p.permission), p.thirdPartyOrigin?.let { "For ${Address.site(it)}" } ?: "", p.value == ContentPermission.VALUE_ALLOW) { on -> Engine.runtime.storageController.setPermission(p, if (on) ContentPermission.VALUE_ALLOW else ContentPermission.VALUE_DENY) } }
        if (known.isNotEmpty()) list.button("Ask me again everywhere") { for (p in known) Engine.runtime.storageController.setPermission(p, ContentPermission.VALUE_PROMPT); sheets.refresh() }
    }, { list.words("The list can’t be read now.") })
}

private fun MainActivity.aboutPage() = sheets.open("About") {
    words("Constellations ${BuildConfig.VERSION_NAME} for Android", 15f, Look.TEXT)
    button("Look for a new version") { Updates.look(this@aboutPage, true) }
    group("Made with")
    words("The engine is Mozilla’s GeckoView ${org.mozilla.geckoview.BuildConfig.MOZILLA_VERSION}, under the Mozilla Public License 2.0; its source is at archive.mozilla.org/pub/firefox/releases. Translation is Mozilla’s too.\n\nLetters: Familjen Grotesk, SIL Open Font License.\n\nShields use EasyList and EasyPrivacy, the lists and page scripts of uBlock Origin and Brave, Peter Lowe’s list, URLhaus, phishing-filter and AdGuard’s list of disguised trackers. They are fetched from their makers and not a part of this app.\n\nDownloads are compared with the Malware Hash Registry of Team Cymru. Leaked passwords: Have I Been Pwned.")
}
