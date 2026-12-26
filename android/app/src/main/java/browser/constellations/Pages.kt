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
        fun showBar(tab: Tab)
        /** The page is on the screen: `whole` with its content, else whatever it has. */
        fun painted(tab: Tab, whole: Boolean)
        fun pressed(tab: Tab, element: GeckoSession.ContentDelegate.ContextElement)
        fun download(tab: Tab, response: WebResponse)
        fun otherApp(tab: Tab, intent: Intent, fallback: String?)
        fun protectedVideo(tab: Tab, answer: (Boolean) -> Unit)
        fun isShown(tab: Tab): Boolean
    }

    private fun settings() = GeckoSessionSettings.Builder().usePrivateMode(false).build()

    /** Opens the tab's page when it is not in memory, and puts others to sleep. */
    fun wake(tab: Tab): GeckoSession {
        tab.used = System.currentTimeMillis()
        tab.session?.takeIf { it.isOpen }?.let { return it }
        val s = GeckoSession(settings())
        tie(tab, s)
        s.open(Engine.runtime)
        tab.progress = 5 // it has everything still before it
        val state = tab.state?.let { runCatching { GeckoSession.SessionState.fromString(it) }.getOrNull() }
        if (state != null && state.size > 0) s.restoreState(state) else if (Address.isWeb(tab.url)) s.loadUri(tab.url)
        tabs.open.filter { it.session != null && it !== tab && !it.playing }.sortedByDescending { it.used }.drop(AWAKE - 1).forEach(::sleep)
        return s
    }

    fun sleep(tab: Tab) { tab.session?.let { tab.session = null; tab.progress = 100; tab.playing = false; tab.painted = false; it.close() } }

    fun load(tab: Tab, url: String) {
        tab.url = url; tab.title = ""; tab.state = null; tab.progress = 5; tab.secure = false; tab.picture = null
        val s = tab.session?.takeIf { it.isOpen }
        if (s != null) s.loadUri(url) else wake(tab)
    }

    private fun tie(tab: Tab, s: GeckoSession) {
        tab.session = s
        s.contentDelegate = Content(tab)
        s.navigationDelegate = Navigation(tab)
        s.progressDelegate = Progress(tab)
        s.permissionDelegate = Permissions(tab)
        s.promptDelegate = Prompts(tab, ui as MainActivity)
        s.scrollDelegate = object : GeckoSession.ScrollDelegate { override fun onScrollChanged(session: GeckoSession, x: Int, y: Int) = ui.scrolled(tab, y) }
        s.mediaSessionDelegate = object : MediaSession.Delegate {
            override fun onPlay(session: GeckoSession, m: MediaSession) { tab.playing = true }
            override fun onPause(session: GeckoSession, m: MediaSession) { tab.playing = false }
            override fun onStop(session: GeckoSession, m: MediaSession) { tab.playing = false }
        }
    }

    private inner class Content(val tab: Tab) : GeckoSession.ContentDelegate {
        override fun onTitleChange(session: GeckoSession, title: String?) { tab.title = (title ?: "").take(300); tabs.titled(tab.url, tab.title); ui.changed(tab) }
        override fun onCloseRequest(session: GeckoSession) = ui.wantsToClose(tab)
        override fun onFullScreen(session: GeckoSession, on: Boolean) = ui.fullscreen(tab, on)
        override fun onContextMenu(session: GeckoSession, x: Int, y: Int, element: GeckoSession.ContentDelegate.ContextElement) = ui.pressed(tab, element)
        override fun onExternalResponse(session: GeckoSession, response: WebResponse) = ui.download(tab, response)
        override fun onFirstComposite(session: GeckoSession) = ui.painted(tab, tab.painted)
        override fun onFirstContentfulPaint(session: GeckoSession) { tab.painted = true; ui.painted(tab, true) }
        override fun onPaintStatusReset(session: GeckoSession) { tab.painted = false }
        override fun onShowDynamicToolbar(geckoSession: GeckoSession) = ui.showBar(tab)
        // The page's own process has ended: Android wanted the memory back, or it fell over.
        override fun onKill(session: GeckoSession) = gone(session)
        override fun onCrash(session: GeckoSession) = gone(session)
        private fun gone(session: GeckoSession) { if (tab.session === session) { tab.session = null; tab.progress = 100; tab.playing = false; tab.painted = false; ui.lost(tab) } }
    }

    private inner class Navigation(val tab: Tab) : GeckoSession.NavigationDelegate {
        override fun onLocationChange(session: GeckoSession, url: String?, perms: MutableList<ContentPermission>, hasUserGesture: Boolean) {
            if (url == null || url == "about:blank" || url.startsWith("data:")) return
            if (url != tab.url) { tab.url = url; tab.title = "" }
            tabs.visited(url, tab.title)
            ui.changed(tab)
        }

        override fun onCanGoBack(session: GeckoSession, can: Boolean) { tab.canBack = can }
        override fun onCanGoForward(session: GeckoSession, can: Boolean) { tab.canForward = can }

        override fun onLoadRequest(session: GeckoSession, r: GeckoSession.NavigationDelegate.LoadRequest): GeckoResult<AllowOrDeny>? {
            return when (Address.schemeOf(r.uri)) {
                "http", "https", "blob", "data" -> GeckoResult.allow()
                "about" -> if (r.uri == "about:blank" || r.uri == "about:srcdoc") GeckoResult.allow() else GeckoResult.deny()
                "javascript", "file", "content", "resource", "chrome", "moz-extension", "android-app", "" -> GeckoResult.deny()
                else -> { if (r.hasUserGesture && ui.isShown(tab)) outside(tab, r.uri); GeckoResult.deny() }
            }
        }

        override fun onNewSession(session: GeckoSession, url: String): GeckoResult<GeckoSession>? {
            if (!Address.isWeb(url) && url != "about:blank" && !url.startsWith("blob:")) return null
            val child = tabs.add(url, tab)
            // The engine opens and loads it by itself.
            val s = GeckoSession(settings())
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

    private inner class Progress(val tab: Tab) : GeckoSession.ProgressDelegate {
        /** A new view begins with an empty page of its own, which must not count as this one. */
        private var begun = false
        override fun onPageStart(session: GeckoSession, url: String) { begun = begun || url != "about:blank"; tab.progress = 5; tab.secure = false; tab.picture = null; ui.changed(tab) }
        override fun onProgressChange(session: GeckoSession, p: Int) { if (!begun) return; tab.progress = p.coerceIn(5, 100); ui.changed(tab) }
        override fun onPageStop(session: GeckoSession, success: Boolean) { if (!begun) return; tab.progress = 100; if (success) tab.guessed = false; ui.changed(tab) }
        override fun onSecurityChange(session: GeckoSession, info: GeckoSession.ProgressDelegate.SecurityInformation) { tab.secure = info.isSecure && !info.isException; ui.changed(tab) }
        override fun onSessionStateChange(session: GeckoSession, state: GeckoSession.SessionState) { tab.state = state.toString() }
    }

    /** This version has no page for permissions yet, so the answer is no, except where that would break reading. */
    private inner class Permissions(val tab: Tab) : PermissionDelegate {
        override fun onContentPermissionRequest(session: GeckoSession, perm: ContentPermission): GeckoResult<Int>? = when (perm.permission) {
            PermissionDelegate.PERMISSION_AUTOPLAY_INAUDIBLE -> GeckoResult.fromValue(ContentPermission.VALUE_ALLOW)
            PermissionDelegate.PERMISSION_MEDIA_KEY_SYSTEM_ACCESS -> GeckoResult<Int>().also { r -> ui.protectedVideo(tab) { yes -> r.complete(if (yes) ContentPermission.VALUE_ALLOW else ContentPermission.VALUE_DENY) } }
            else -> GeckoResult.fromValue(ContentPermission.VALUE_DENY)
        }

        override fun onAndroidPermissionsRequest(session: GeckoSession, permissions: Array<out String>?, callback: PermissionDelegate.Callback) = callback.reject()
        override fun onMediaPermissionRequest(session: GeckoSession, uri: String, video: Array<out PermissionDelegate.MediaSource>?, audio: Array<out PermissionDelegate.MediaSource>?, callback: PermissionDelegate.MediaCallback) = callback.reject()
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
        /** So many pages stay in memory. */
        const val AWAKE = 6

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
