package browser.constellations

import android.os.Handler
import android.os.Looper
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

/** The app's own questions to servers: rates, leaks, new versions, your AI. None of them says who or what is asking. */
object Net {
    private val work = Executors.newCachedThreadPool()
    private val main = Handler(Looper.getMainLooper())

    /** Does something aside and gives its result, or what went wrong, on the main thread. */
    fun <T> aside(work: () -> T, then: (Result<T>) -> Unit) = this.work.execute { val r = runCatching(work); main.post { then(r) } }
    fun main(then: () -> Unit) = main.post(then)
    fun main(later: Long, then: () -> Unit) = main.postDelayed(then, later)

    fun open(url: String, heads: Map<String, String> = emptyMap(), body: ByteArray? = null, wait: Int = 15_000): HttpURLConnection {
        if (!Address.isWeb(url)) throw IOException("not a web address")
        val c = URL(url).openConnection() as HttpURLConnection
        c.connectTimeout = minOf(wait, 15_000); c.readTimeout = wait
        c.useCaches = false
        c.instanceFollowRedirects = false
        c.setRequestProperty("User-Agent", "Mozilla/5.0 (Android; Mobile)") // Android's own would name the phone
        for ((k, v) in heads) c.setRequestProperty(k, v)
        if (body != null) { c.requestMethod = "POST"; c.doOutput = true; c.setFixedLengthStreamingMode(body.size) /* so that it is never sent a second time by itself */; c.outputStream.use { it.write(body) } }
        return c
    }

    /** The text at an address. `ok`: whether an address may be asked, also one that a server sends on to. */
    fun text(url: String, heads: Map<String, String> = emptyMap(), most: Int = 4_000_000, wait: Int = 15_000, ok: (String) -> Boolean = Address::isWeb): String {
        var at = url
        repeat(6) {
            if (!ok(at)) throw IOException("not asked: $at")
            // What only one server may see does not go along to another.
            val c = open(at, if (Address.origin(at) == Address.origin(url)) heads else emptyMap(), wait = wait)
            try {
                val code = c.responseCode
                if (code in 300..399) { at = URL(URL(at), c.getHeaderField("Location") ?: throw IOException("status $code")).toString(); return@repeat }
                if (code !in 200..299) throw Refused(code, said(c))
                return c.inputStream.use { String(it.readNBytesUpTo(most), Charsets.UTF_8) }
            } finally { c.disconnect() }
        }
        throw IOException("sent on too often")
    }
    /** Keeps what is at an address in a file. `go` turns false when it has to stop; `told` hears how much is there. */
    fun file(url: String, to: java.io.File, most: Long, ok: (String) -> Boolean, go: () -> Boolean, told: (Long) -> Unit = {}) {
        var at = url
        repeat(6) {
            if (!ok(at)) throw IOException("not asked: $at")
            val c = open(at, wait = 30_000)
            try {
                val code = c.responseCode
                if (code in 300..399) { at = URL(URL(at), c.getHeaderField("Location") ?: throw IOException("status $code")).toString(); return@repeat }
                if (code !in 200..299) throw Refused(code, "")
                var sum = 0L
                c.inputStream.use { i -> to.outputStream().use { o ->
                    val b = ByteArray(1 shl 16)
                    while (true) { if (!go()) throw IOException("stopped"); val n = i.read(b); if (n < 0) break; sum += n; if (sum > most) throw IOException("too large"); o.write(b, 0, n); told(sum) }
                } }
                return
            } finally { c.disconnect() }
        }
        throw IOException("sent on too often")
    }
    class Refused(val code: Int, val words: String) : IOException("status $code")

    /** What a server says about an error, shortened. */
    fun said(c: HttpURLConnection): String = runCatching {
        val t = c.errorStream?.use { String(it.readNBytesUpTo(20_000)) } ?: ""
        val o = org.json.JSONObject(t)
        (o.optJSONObject("error")?.optString("message") ?: listOf("message", "detail", "error").firstNotNullOfOrNull { k -> o.optString(k).ifEmpty { null } } ?: "").filter { it >= ' ' }.take(240)
    }.getOrDefault("")
}
