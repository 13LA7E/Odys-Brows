package browser.constellations

import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.text.TextUtils
import android.util.Base64
import org.mozilla.geckoview.AllowOrDeny
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoSession.PermissionDelegate
import org.mozilla.geckoview.GeckoSession.PermissionDelegate.ContentPermission
import org.mozilla.geckoview.GeckoSessionSettings
import org.mozilla.geckoview.MediaSession
import org.mozilla.geckoview.TranslationsController
import org.mozilla.geckoview.WebRequestError
import org.mozilla.geckoview.WebResponse

/** Ties a tab to a page of the engine, and decides what pages may do. */
class Pages(private val tabs: Tabs, private val ui: Ui) {
    interface Ui {
        fun changed(tab: Tab)
        fun scrolled(tab: Tab, y: Int)
        fun fullscreen(tab: Tab, on: Boolean)
        fun opened(tab: Tab, from: Tab)
        fun wantsToClose(tab: Tab)
        fun lost(tab: Tab)
        /** The page began to play something, or stopped. */
        fun heard(tab: Tab, on: Boolean)
        /** It began to use the camera or the microphone, or stopped. */
        fun uses(tab: Tab)
        /** The page is on the screen: `whole` with its content, else whatever it has. */
        fun painted(tab: Tab, whole: Boolean)
        fun pressed(tab: Tab, element: GeckoSession.ContentDelegate.ContextElement)
        fun download(tab: Tab, response: WebResponse)
        fun otherApp(tab: Tab, intent: Intent, fallback: String?)
        /** Asks the owner whether this site may do something. The site's wish is a half sentence. */
        fun mayIt(tab: Tab, wish: String, note: String, answer: (Boolean) -> Unit)
        /** What Android itself has to allow the app first. */
        fun androidLets(rights: List<String>): Boolean
        fun askAndroid(rights: List<String>, answer: (Boolean) -> Unit)
        fun isShown(tab: Tab): Boolean
    }

    private fun settings(tab: Tab) = GeckoSessionSettings.Builder().usePrivateMode(tab.private)
        .userAgentMode(if (tab.desktop) GeckoSessionSettings.USER_AGENT_MODE_DESKTOP else GeckoSessionSettings.USER_AGENT_MODE_MOBILE)
        .viewportMode(if (tab.desktop) GeckoSessionSettings.VIEWPORT_MODE_DESKTOP else GeckoSessionSettings.VIEWPORT_MODE_MOBILE).build()

    /** Opens the tab's page when it is not in memory, and puts others to sleep. */
    fun wake(tab: Tab): GeckoSession {
        tab.used = System.currentTimeMillis()
        tab.session?.takeIf { it.isOpen }?.let { return it }
        tab.desktop = Address.site(tab.url) in Prefs.desktopSites
        val s = GeckoSession(settings(tab))
        tie(tab, s)
        s.open(Engine.runtime)
        tab.progress = 5 // it has everything still before it
        val state = tab.state?.let { runCatching { GeckoSession.SessionState.fromString(it) }.getOrNull() }
        // What is forgotten when the app closes is gone before the first page asks for it.
        Engine.whenClean { if (s.isOpen) { if (state != null && state.size > 0) s.restoreState(state) else if (Address.isWeb(tab.url)) s.loadUri(tab.url) } }
        rest(Engine.awake - 1, tab)
        return s
    }

    /** Puts pages to sleep but for the `n` last used, the one in front and those that play. They come back where they were. */
    fun rest(n: Int, front: Tab) = tabs.open.filter { it.session != null && it !== front && !it.playing && it.uses == 0 }.sortedByDescending { it.used }.drop(n).forEach(::sleep)

    fun sleep(tab: Tab) { tab.session?.let { played(tab)?.let(Now::end); tab.session = null; tab.progress = 100; tab.playing = false; tab.media = null; tab.painted = false; tab.readable = false; tab.translated = false; tab.uses = 0; it.close() } }

    fun load(tab: Tab, url: String) {
        tab.url = url; tab.title = ""; tab.state = null; tab.progress = 5; tab.secure = false; tab.picture = null
        val s = tab.session?.takeIf { it.isOpen }
        look(tab)
        if (s != null) s.loadUri(url) else wake(tab)
    }

    /** As a computer or as a phone, whichever this site is set to. True when that is a change. */
    fun look(tab: Tab): Boolean {
        val want = Address.site(tab.url) in Prefs.desktopSites
        if (want == tab.desktop) return false
        tab.desktop = want
        tab.session?.settings?.run {
            userAgentMode = if (want) GeckoSessionSettings.USER_AGENT_MODE_DESKTOP else GeckoSessionSettings.USER_AGENT_MODE_MOBILE
            viewportMode = if (want) GeckoSessionSettings.VIEWPORT_MODE_DESKTOP else GeckoSessionSettings.VIEWPORT_MODE_MOBILE
        }
        return true
    }

    private fun played(tab: Tab) = (Now.playing as? PagePlay)?.takeIf { it.tab === tab }

    private fun tie(tab: Tab, s: GeckoSession) {
        (ui as? MainActivity)?.let { s.selectionActionDelegate = Chosen(it, tab) }
        tab.session = s
        s.contentDelegate = Content(tab)
        s.navigationDelegate = Navigation(tab)
        s.progressDelegate = Progress(tab)
        s.permissionDelegate = Permissions(tab)
        s.promptDelegate = Prompts(tab, ui as MainActivity)
        s.scrollDelegate = object : GeckoSession.ScrollDelegate { override fun onScrollChanged(session: GeckoSession, x: Int, y: Int) = ui.scrolled(tab, y) }
        s.mediaDelegate = object : GeckoSession.MediaDelegate {
            override fun onRecordingStatusChanged(session: GeckoSession, devices: Array<out GeckoSession.MediaDelegate.RecordingDevice>) {
                tab.uses = devices.fold(0) { n, d -> n or if (d.type == GeckoSession.MediaDelegate.RecordingDevice.Type.CAMERA) 1 else 2 }
                ui.uses(tab)
            }
        }
        s.mediaSessionDelegate = object : MediaSession.Delegate {
            override fun onPlay(session: GeckoSession, m: MediaSession) { tab.playing = true; tab.media = m; if (tab.muted) m.muteAudio(true); ui.heard(tab, true); ui.changed(tab) }
            override fun onPause(session: GeckoSession, m: MediaSession) { tab.playing = false; ui.heard(tab, false); ui.changed(tab) }
            override fun onStop(session: GeckoSession, m: MediaSession) { tab.playing = false; ui.heard(tab, false); ui.changed(tab) }
            override fun onMetadata(session: GeckoSession, m: MediaSession, meta: MediaSession.Metadata) {
                tab.track = (meta.title ?: "").take(200); tab.cover = null
                meta.artwork?.getBitmap(512)?.accept({ b -> if (tab.media === m) { tab.cover = b; played(tab)?.let(Now::changed) } }, { })
                played(tab)?.let(Now::changed)
            }
            override fun onFeatures(session: GeckoSession, m: MediaSession, features: Long) { tab.offers = features; played(tab)?.let(Now::changed) }
            override fun onPositionState(session: GeckoSession, m: MediaSession, state: MediaSession.PositionState) { played(tab)?.place(state.duration, state.position) }
            override fun onFullscreen(session: GeckoSession, m: MediaSession, on: Boolean, meta: MediaSession.ElementMetadata?) { tab.shape = meta?.takeIf { on && it.width > 0 && it.height > 0 }?.let { android.util.Rational(it.width.toInt(), it.height.toInt()) } }
            override fun onDeactivated(session: GeckoSession, m: MediaSession) { tab.playing = false; tab.media = null; tab.track = ""; tab.cover = null; tab.offers = 0; played(tab)?.let { if (it.taken) it.state(false) else Now.end(it) }; ui.changed(tab) }
        }
        s.setTranslationsSessionDelegate(object : TranslationsController.SessionTranslation.Delegate {
            override fun onTranslationStateChange(session: GeckoSession, state: TranslationsController.SessionTranslation.TranslationState?) {
                val d = state?.detectedLanguages
                tab.foreign = d?.docLangTag?.takeIf { d.isDocLangTagSupported && it.substringBefore('-') != Prefs.translateTo }
                tab.translated = state?.requestedTranslationPair != null
                ui.changed(tab)
            }
        })
    }

    /** A tab whose page something else opens: an extension. */
    fun extra(url: String): Pair<Tab, GeckoSession> { val t = tabs.add(url, tabs.active.takeIf { !it.isHome }); val s = GeckoSession(settings(t)); tie(t, s); t.progress = 5; return t to s }

    private inner class Content(val tab: Tab) : GeckoSession.ContentDelegate {
        override fun onTitleChange(session: GeckoSession, title: String?) { val name = (title ?: "").take(300); if (tab !== tabs.active && Places.news(name) > Places.news(tab.title)) tab.news = true; tab.title = name; if (!tab.private && Address.isWeb(tab.url)) tabs.book.titled(tab.url, tab.title); ui.changed(tab) }
        override fun onCloseRequest(session: GeckoSession) = ui.wantsToClose(tab)
        override fun onFullScreen(session: GeckoSession, on: Boolean) = ui.fullscreen(tab, on)
        override fun onContextMenu(session: GeckoSession, x: Int, y: Int, element: GeckoSession.ContentDelegate.ContextElement) = ui.pressed(tab, element)
        override fun onExternalResponse(session: GeckoSession, response: WebResponse) = ui.download(tab, response)
        override fun onFirstComposite(session: GeckoSession) = ui.painted(tab, tab.painted)
        override fun onFirstContentfulPaint(session: GeckoSession) { tab.painted = true; ui.painted(tab, true) }
        override fun onPaintStatusReset(session: GeckoSession) { tab.painted = false }
        override fun onWebAppManifest(session: GeckoSession, manifest: org.json.JSONObject) { tab.signs = Pin.signs(manifest) }
        // The page's own process has ended: Android wanted the memory back, or it fell over.
        override fun onKill(session: GeckoSession) = gone(session)
        override fun onCrash(session: GeckoSession) = gone(session)
        private fun gone(session: GeckoSession) { if (tab.session === session) { played(tab)?.let(Now::end); tab.session = null; tab.progress = 100; tab.playing = false; tab.painted = false; tab.uses = 0; ui.lost(tab) } }
    }

    private inner class Navigation(val tab: Tab) : GeckoSession.NavigationDelegate {
        override fun onLocationChange(session: GeckoSession, url: String?, perms: MutableList<ContentPermission>, hasUserGesture: Boolean) {
            if (url == null || url == "about:blank" || url.startsWith("data:")) return
            // Our own warning stands in for the page that it is about.
            val warning = Engine.base.isNotEmpty() && url.startsWith(Engine.base)
            val at = if (warning) Uri.parse(url).getQueryParameter("u")?.takeIf(Address::isWeb) ?: return else url
            if (!hasUserGesture) Address.searchAgain(tab.url, at)?.let { again -> if (tab.sought != again) { tab.sought = again; session.loadUri(again); return } }
            if (at != tab.url) { if (Address.host(at) != Address.host(tab.url)) tab.signs = emptyList(); tab.url = at; tab.title = ""; tab.foreign = null; tab.translated = false; tab.passed = false; tab.read = -1f }
            if (!warning) tabs.visited(tab)
            ui.changed(tab)
        }

        override fun onCanGoBack(session: GeckoSession, can: Boolean) { tab.canBack = can }
        override fun onCanGoForward(session: GeckoSession, can: Boolean) { tab.canForward = can }

        override fun onLoadRequest(session: GeckoSession, r: GeckoSession.NavigationDelegate.LoadRequest): GeckoResult<AllowOrDeny>? {
            // A new tab that is filled afterwards: window.open('') in a page, or the engine showing a PDF that a site sends as a download.
            if (r.uri.isEmpty() && r.target == GeckoSession.NavigationDelegate.TARGET_WINDOW_NEW) return GeckoResult.allow()
            return when (Address.schemeOf(r.uri)) {
                "http", "https", "blob", "data" -> GeckoResult.allow()
                "about" -> if (r.uri == "about:blank" || r.uri == "about:srcdoc") GeckoResult.allow() else GeckoResult.deny()
                "javascript", "file", "content", "resource", "chrome", "android-app", "" -> GeckoResult.deny()
                "moz-extension" -> if (Engine.base.isNotEmpty() && r.uri.startsWith("${Engine.base}danger.html?")) GeckoResult.allow() else GeckoResult.deny()
                else -> { if (r.hasUserGesture && ui.isShown(tab)) outside(tab, r.uri); GeckoResult.deny() }
            }
        }

        override fun onNewSession(session: GeckoSession, url: String): GeckoResult<GeckoSession>? {
            if (!Address.isWeb(url) && url != "about:blank" && url.isNotEmpty() && !url.startsWith("blob:")) return null
            val child = tabs.add(url.ifEmpty { "about:blank" }, tab)
            // The engine opens and loads it by itself.
            val s = GeckoSession(settings(child))
            tie(child, s)
            child.progress = 5
            ui.opened(child, tab)
            return GeckoResult.fromValue(s)
        }

        override fun onLoadError(session: GeckoSession, url: String?, error: WebRequestError): GeckoResult<String>? {
            tab.progress = 100
            return GeckoResult.fromValue(errorPage(url ?: tab.url, error, tab.guessed))
        }
    }

    @androidx.annotation.OptIn(org.mozilla.geckoview.ExperimentalGeckoViewApi::class)
    private fun readable(tab: Tab, session: GeckoSession) = session.sessionPageExtractor.pageMetadata.accept({ m -> if (tab.session === session) tab.readable = m?.isReaderable == true }, { })

    private inner class Progress(val tab: Tab) : GeckoSession.ProgressDelegate {
        /** A new view begins with an empty page of its own, which must not count as this one. */
        private var begun = false
        override fun onPageStart(session: GeckoSession, url: String) { tab.readable = false; begun = begun || url != "about:blank"; tab.progress = 5; tab.secure = false; tab.picture = null; ui.changed(tab) }
        override fun onProgressChange(session: GeckoSession, p: Int) { if (!begun) return; tab.progress = p.coerceIn(5, 100); ui.changed(tab) }
        override fun onPageStop(session: GeckoSession, success: Boolean) {
            if (!begun) return
            tab.progress = 100
            if (success) { tab.guessed = false; readable(tab, session) }
            ui.changed(tab)
        }
        override fun onSecurityChange(session: GeckoSession, info: GeckoSession.ProgressDelegate.SecurityInformation) { tab.secure = info.isSecure && !info.isException; ui.changed(tab) }
        override fun onSessionStateChange(session: GeckoSession, state: GeckoSession.SessionState) { tab.state = state.toString() }
    }

    /** What a site wants beyond showing itself. It is asked once; the answers are in Settings > Sites. */
    private inner class Permissions(val tab: Tab) : PermissionDelegate {
        override fun onContentPermissionRequest(session: GeckoSession, perm: ContentPermission): GeckoResult<Int>? {
            val (wish, note) = when (perm.permission) {
                PermissionDelegate.PERMISSION_AUTOPLAY_INAUDIBLE -> return GeckoResult.fromValue(ContentPermission.VALUE_ALLOW)
                PermissionDelegate.PERMISSION_GEOLOCATION -> "know where you are" to ""
                PermissionDelegate.PERMISSION_MEDIA_KEY_SYSTEM_ACCESS -> "play protected video" to "For this Android gives the site a number that stands for your phone. Films and series need it."
                PermissionDelegate.PERMISSION_STORAGE_ACCESS -> "know you on ${Address.site(tab.url)}" to "${Address.site(perm.thirdPartyOrigin ?: "")} is a part of this page. With this it can use its own cookies here, which some sign-ins need, and see that it is you."
                PermissionDelegate.PERMISSION_LOCAL_NETWORK_ACCESS, PermissionDelegate.PERMISSION_LOCAL_DEVICE_ACCESS -> "reach other devices in your network" to "Such as a printer or a router. Few sites need this."
                else -> return GeckoResult.fromValue(ContentPermission.VALUE_DENY)
            }
            return GeckoResult<Int>().also { r -> ui.mayIt(tab, wish, note) { yes -> r.complete(if (yes) ContentPermission.VALUE_ALLOW else ContentPermission.VALUE_DENY) } }
        }

        /** What the owner just said about the camera or the microphone, so that they are not asked twice. */
        private var said = Triple("", false, 0L)
        private fun devices(camera: Boolean, voice: Boolean) = listOfNotNull("camera".takeIf { camera }, "microphone".takeIf { voice }).joinToString(" and ")

        override fun onAndroidPermissionsRequest(session: GeckoSession, permissions: Array<out String>?, callback: PermissionDelegate.Callback) {
            val rights = permissions?.toList() ?: emptyList()
            val what = devices(android.Manifest.permission.CAMERA in rights, android.Manifest.permission.RECORD_AUDIO in rights)
            fun android() = ui.askAndroid(rights) { yes -> if (yes) callback.grant() else callback.reject() }
            // Android's own question does not say which site it is, so ours comes first. For the place it already did.
            if (what.isEmpty() || ui.androidLets(rights)) android() else ui.mayIt(tab, "use your $what", "Until you leave the page.") { yes -> said = Triple(what, yes, System.currentTimeMillis()); if (yes) android() else callback.reject() }
        }

        override fun onMediaPermissionRequest(session: GeckoSession, uri: String, video: Array<out PermissionDelegate.MediaSource>?, audio: Array<out PermissionDelegate.MediaSource>?, callback: PermissionDelegate.MediaCallback) {
            // The front camera first, as for a call.
            val camera = video?.filter { it.source == PermissionDelegate.MediaSource.SOURCE_CAMERA }?.let { l -> l.find { "front" in (it.name ?: "").lowercase() } ?: l.firstOrNull() }
            val voice = audio?.firstOrNull { it.source == PermissionDelegate.MediaSource.SOURCE_MICROPHONE }
            if (camera == null && voice == null) { callback.reject(); return }
            val what = devices(camera != null, voice != null)
            val known = said
            said = Triple("", false, 0L)
            if (known.first == what && System.currentTimeMillis() - known.third < 30_000) { if (known.second) callback.grant(camera, voice) else callback.reject(); return }
            ui.mayIt(tab, "use your $what", "Until you leave the page.") { yes ->
                if (!yes) callback.reject() else ui.askAndroid(listOfNotNull(camera?.let { android.Manifest.permission.CAMERA }, voice?.let { android.Manifest.permission.RECORD_AUDIO })) { ok -> if (ok) callback.grant(camera, voice) else callback.reject() }
            }
        }
    }

    /** A link that another app opens (mail, telephone, a shop). The page gets no say in which part of that app. */
    @SuppressLint("UnsafeImplicitIntentLaunch")
    private fun outside(tab: Tab, url: String) {
        val asked = runCatching { if (url.startsWith("intent:")) Intent.parseUri(url, Intent.URI_INTENT_SCHEME) else Intent(Intent.ACTION_VIEW, Uri.parse(url)) }.getOrNull() ?: return
        val fallback = asked.getStringExtra("browser_fallback_url")?.takeIf(Address::isWeb)
        val to = asked.data
        val scheme = to?.scheme?.lowercase()
        if (to == null || scheme in setOf("file", "content", "javascript", "data", "about", "intent")) { fallback?.let { load(tab, it) }; return }
        // Only the address and the app's name are taken over: no extras, no class, no permissions.
        val clean = Intent(Intent.ACTION_VIEW, to).addCategory(Intent.CATEGORY_BROWSABLE).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        asked.`package`?.let(clean::setPackage)
        ui.otherApp(tab, clean, fallback)
    }

    companion object {
        fun errorPage(url: String, e: WebRequestError, guessed: Boolean): String {
            val (title, words) = when (e.code) {
                WebRequestError.ERROR_UNKNOWN_HOST -> "This site can’t be found" to "Check the address for a typing mistake."
                WebRequestError.ERROR_OFFLINE -> "You’re offline" to "Check the Wi-Fi or mobile connection, then try again."
                WebRequestError.ERROR_NET_TIMEOUT -> "This site takes too long to answer" to "It may be busy or down."
                WebRequestError.ERROR_CONNECTION_REFUSED, WebRequestError.ERROR_NET_RESET, WebRequestError.ERROR_NET_INTERRUPT -> "This site can’t be reached" to "It ended the connection."
                WebRequestError.ERROR_SECURITY_SSL, WebRequestError.ERROR_SECURITY_BAD_CERT, WebRequestError.ERROR_BAD_HSTS_CERT -> "This connection isn’t safe" to "The site couldn’t prove that it is what it says. Somebody could be reading along, so the page was not opened."
                WebRequestError.ERROR_REDIRECT_LOOP -> "This page sends itself in circles" to "Deleting the site’s cookies may help."
                WebRequestError.ERROR_SAFEBROWSING_MALWARE_URI, WebRequestError.ERROR_SAFEBROWSING_HARMFUL_URI, WebRequestError.ERROR_SAFEBROWSING_UNWANTED_URI, WebRequestError.ERROR_SAFEBROWSING_PHISHING_URI -> "This page is dangerous" to "It is on a list of pages that steal passwords or spread harmful programs, so it was not opened."
                else -> "This page can’t be opened" to "Something went wrong while loading it."
            }
            val danger = e.category == WebRequestError.ERROR_CATEGORY_SAFEBROWSING
            val h = TextUtils.htmlEncode(url)
            // Only offered when the owner typed no "https://" and the site does not answer there at all.
            val plain = if (guessed && url.startsWith("https://") && e.code in setOf(WebRequestError.ERROR_CONNECTION_REFUSED, WebRequestError.ERROR_NET_TIMEOUT, WebRequestError.ERROR_NET_RESET, WebRequestError.ERROR_NET_INTERRUPT))
                "<a class=\"q\" href=\"${TextUtils.htmlEncode("http://" + url.substring(8))}\">Try without encryption</a>" else ""
            val html = """<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>$title</title>
<style>html{background:#0a0c0f;color:#e8ecef;font:16px/1.6 system-ui,sans-serif}body{margin:0;padding:96px 28px}h1{font-size:28px;line-height:1.15;font-weight:600;letter-spacing:-.4px;margin:22px 0 10px}p{color:#aeb7bf;margin:0 0 8px}.u{color:#7d868f;font-size:14px;overflow-wrap:anywhere}a{display:inline-flex;align-items:center;height:48px;padding:0 24px;margin:20px 8px 0 0;border-radius:24px;background:#5ad0f0;color:#00131b;font-weight:600;text-decoration:none}.q{background:none;color:#aeb7bf;font-weight:400;padding:0 8px}</style>
<svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="#5ad0f0" stroke-width="1.6"><path d="${Look.STAR}"/></svg><h1>$title</h1><p>$words</p><p class="u">$h</p>${if (danger) "" else "<a href=\"$h\">Try again</a>"}$plain"""
            return "data:text/html;charset=utf-8;base64," + Base64.encodeToString(html.toByteArray(), Base64.NO_WRAP)
        }
    }
}
