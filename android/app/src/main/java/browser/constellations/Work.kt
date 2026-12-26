package browser.constellations

import android.annotation.SuppressLint
import android.graphics.SurfaceTexture
import android.net.Uri
import android.os.SystemClock
import android.view.MotionEvent
import android.view.TextureView
import android.widget.LinearLayout
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoSession.PromptDelegate
import org.mozilla.geckoview.GeckoView
import org.mozilla.geckoview.WebResponse

/**
 * The desktop's Pictures and PDF pages (`ui/pictures.js`, `ui/pdfpage.js`), as they are. They run in a view of their own as
 * a plain page without any way into the app: a file comes in through the chooser and what they make goes out as a download.
 */
fun MainActivity.workPage(kind: String, given: Pair<String, Uri>? = null, safe: Boolean = false) {
    val name = if (kind == "pdf") "PDF" else "Pictures"
    val s = GeckoSession()
    val home = "resource://android/assets/work/index.html"
    var view: GeckoView? = null
    var hand = given?.second
    var touched = false
    s.promptDelegate = object : PromptDelegate {
        override fun onFilePrompt(session: GeckoSession, p: PromptDelegate.FilePrompt): GeckoResult<PromptDelegate.PromptResponse> {
            hand?.let { hand = null; return GeckoResult.fromValue(p.confirm(this@workPage, it)) }
            val r = GeckoResult<PromptDelegate.PromptResponse>()
            pickFiles(arrayOf(if (kind == "pdf") "application/pdf" else "image/*"), true) { l -> r.complete(if (l.isEmpty()) p.dismiss() else p.confirm(this@workPage, l.toTypedArray())) }
            return r
        }
    }
    s.navigationDelegate = object : GeckoSession.NavigationDelegate {
        override fun onLoadRequest(session: GeckoSession, r: GeckoSession.NavigationDelegate.LoadRequest) = if (r.uri.startsWith("$home#") || r.uri.startsWith("blob:")) GeckoResult.allow() else GeckoResult.deny()
    }
    s.contentDelegate = object : GeckoSession.ContentDelegate {
        override fun onFirstContentfulPaint(session: GeckoSession) { view?.placed() }
        override fun onExternalResponse(session: GeckoSession, response: WebResponse) = offer(response, "", private = false, ask = false, end = ".keep", safe = safe)
        override fun onTitleChange(session: GeckoSession, title: String?) {
            // A page may only open the chooser when it was touched, so the app touches it.
            val v = view?.takeIf { title == "ready" && !touched } ?: return
            touched = true
            v.postDelayed({
                val t = SystemClock.uptimeMillis()
                for ((what, at) in listOf(MotionEvent.ACTION_DOWN to t, MotionEvent.ACTION_UP to t + 40)) MotionEvent.obtain(t, at, what, v.width / 2f, v.height / 2f, 0).let { v.onTouchEvent(it); it.recycle() }
            }, 300)
        }
        override fun onCrash(session: GeckoSession) = ended()
        override fun onKill(session: GeckoSession) = ended()
        private fun ended() { if (sheets.top == name) { sheets.back(); say("$name was closed: there was too little memory") } }
    }
    sheets.open(name, { view?.releaseSession(); s.close() }) {
        view?.releaseSession()
        val v = inner(s) {
            s.open(Engine.runtime)
            s.loadUri("$home#${Uri.encode("%s;%06x;%06x".format(kind, Look.ACCENT and 0xFFFFFF, Look.BG and 0xFFFFFF) + if (given == null) "" else ":${given.first}")}")
        }
        view = v
        addView(v, LinearLayout.LayoutParams(-1, 0, 1f))
    }
}

/** A page inside one of the app's own pages, such as an extension's window. Call `placed` when its page was drawn first. */
@SuppressLint("ClickableViewAccessibility")
fun MainActivity.inner(s: GeckoSession, begin: () -> Unit) = GeckoView(this).apply {
    setViewBackend(GeckoView.BACKEND_TEXTURE_VIEW) // the other kind stays black above a second page
    (0 until childCount).map(::getChildAt).filterIsInstance<TextureView>().forEach { it.surfaceTextureListener = Calm(it.surfaceTextureListener ?: return@forEach) }
    setSession(s)
    coverUntilFirstPaint(Look.BG)
    setOnTouchListener { v, e -> v.parent.requestDisallowInterceptTouchEvent(true); v.onTouchEvent(e) }
    postDelayed({ if (isAttachedToWindow && !s.isOpen) begin() }, if (Motion.on) Motion.CALM + 60 else 0) // once it stands still
}

/**
 * After every picture GeckoView (162) hands the engine the same surface as if it was a new one (`onSurfaceTextureUpdated` in
 * its SurfaceViewWrapper), so the engine draws again, without end. That word is held back; the others are passed on.
 */
private class Calm(private val to: TextureView.SurfaceTextureListener) : TextureView.SurfaceTextureListener by to {
    override fun onSurfaceTextureUpdated(surface: SurfaceTexture) = Unit
}

/**
 * Tells the engine where on the screen the view is, which screen readers need. Android makes that call for the other kind
 * of view only. The engine skips what did not change, so the place is moved and moved back before anything is drawn, and
 * what it hears before a screen reader has seen the page it forgets, so it is told again a little later.
 */
fun GeckoView.placed() {
    fun tell() { for (y in listOf(1f, 0f)) { translationY = y; gatherTransparentRegion(android.graphics.Region()) } }
    for (wait in listOf(0L, 700L, 2500L)) postDelayed({ if (isAttachedToWindow) tell() }, wait)
}
