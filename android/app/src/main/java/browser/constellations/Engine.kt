package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import org.json.JSONObject
import org.mozilla.geckoview.ContentBlocking
import org.mozilla.geckoview.GeckoRuntime
import org.mozilla.geckoview.GeckoRuntimeSettings
import org.mozilla.geckoview.WebExtension

/** The engine (Mozilla's GeckoView) and the port to our own built-in extension: ad blocker and calculator. */
@SuppressLint("StaticFieldLeak") // holds the application's context only
object Engine {
    lateinit var runtime: GeckoRuntime
        private set
    lateinit var tabs: Tabs
        private set
    private var port: WebExtension.Port? = null
    private val waiting = HashMap<Int, (JSONObject) -> Unit>()
    private var number = 0
    private val main = Handler(Looper.getMainLooper())
    private const val SHIELDS = "shields@constellations"

    fun start(c: Context) {
        if (::runtime.isInitialized) return
        val app = c.applicationContext
        tabs = Tabs(app)
        val blocking = ContentBlocking.Settings.Builder()
            // Our own extension blocks trackers, so that the switch in the page menu holds for all of it
            // (the engine's exception for a site had no effect when tried). Its cookie walls stay.
            .antiTracking(ContentBlocking.AntiTracking.NONE)
            .cookieBehavior(ContentBlocking.CookieBehavior.ACCEPT_FIRST_PARTY_AND_ISOLATE_OTHERS)
            .queryParameterStrippingEnabled(true)
            .build()
        runtime = GeckoRuntime.create(app, GeckoRuntimeSettings.Builder()
            .contentBlocking(blocking)
            .globalPrivacyControlEnabled(true)
            .aboutConfigEnabled(false)
            .extensionsWebAPIEnabled(false)
            .remoteDebuggingEnabled(BuildConfig.DEBUG)
            .consoleOutput(BuildConfig.DEBUG)
            .preferredColorScheme(GeckoRuntimeSettings.COLOR_SCHEME_SYSTEM)
            .build())
        runtime.webExtensionController.ensureBuiltIn("resource://android/assets/shields/", SHIELDS).accept({ ext ->
            ext?.setMessageDelegate(object : WebExtension.MessageDelegate {
                override fun onConnect(p: WebExtension.Port) {
                    // Only the extension's own background page. A script in a web page is refused.
                    if (p.sender.environmentType != WebExtension.MessageSender.ENV_TYPE_EXTENSION || p.sender.webExtension.id != SHIELDS) { p.disconnect(); return }
                    port = p
                    p.setDelegate(object : WebExtension.PortDelegate {
                        override fun onPortMessage(message: Any, from: WebExtension.Port) { (message as? JSONObject)?.let { m -> waiting.remove(m.optInt("id"))?.invoke(m) } }
                        override fun onDisconnect(gone: WebExtension.Port) { if (port === gone) port = null }
                    })
                }
            }, "shields")
        }, { e -> Log.e("Constellations", "The ad blocker did not start", e) })
    }

    /** Asks the extension. `answer` is not called when there is none within two seconds. */
    fun ask(what: String, vararg more: Pair<String, Any>, answer: (JSONObject) -> Unit) {
        val p = port ?: return
        val id = ++number
        waiting[id] = answer
        main.postDelayed({ waiting.remove(id) }, 2000)
        p.postMessage(JSONObject().put("id", id).put("ask", what).apply { more.forEach { put(it.first, it.second) } })
    }
}
