package browser.constellations

import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.net.Uri
import org.json.JSONObject

/** A website on the phone's home screen, with the site's own icon. */
object Pin {
    const val PINNED = "pinned"
    fun possible(c: Context) = c.getSystemService(ShortcutManager::class.java)?.isRequestPinShortcutSupported == true

    /** The icons a site names in its manifest, the largest first; those that are made to be cut into a shape come before others of their size. */
    fun signs(manifest: JSONObject): List<String> {
        val l = manifest.optJSONArray("icons") ?: return emptyList()
        return (0 until minOf(l.length(), 40)).mapNotNull(l::optJSONObject).filter { Address.isWeb(it.optString("src")) && "svg" !in it.optString("type") + it.optString("src").substringBefore('?').takeLast(4) }
            .sortedByDescending { i -> (Regex("\\d+").findAll(i.optString("sizes")).maxOfOrNull { it.value.toIntOrNull() ?: 0 } ?: 0).coerceAtMost(512) * 2 + if ("maskable" in i.optString("purpose")) 1 else 0 }.map { it.getString("src") }
    }

    /** Whether a pinned address and an open tab belong together: the front page of a site stands for all of it, any other for itself. */
    fun same(pinned: String, open: String) = if (Address.path(pinned).isEmpty()) Address.site(pinned) == Address.site(open) else pinned.trimEnd('/') == open.trimEnd('/')

    /** The site's own icon, if the page in front names one that can be had. */
    fun picture(ui: MainActivity, t: Tab, then: (Bitmap?) -> Unit) {
        val url = t.url
        Engine.ask("icons") { a ->
            val more = a.optJSONArray("icons")?.let { l -> (0 until minOf(l.length(), 8)).map(l::optString) } ?: emptyList()
            Net.aside({ (t.signs.take(3) + more).filter { near(it, url) }.distinct().take(6).firstNotNullOfOrNull { fetch(ui, it, url) } }) { r -> then(r.getOrNull()) }
        }
    }

    fun put(ui: MainActivity, t: Tab) {
        val url = t.url
        val name = (if (Address.path(url).isEmpty()) Address.name(url) else t.name).take(40)
        picture(ui, t) { b ->
            val icon = whole(ui, b, name)
            val open = Intent(ui, MainActivity::class.java).setAction(Intent.ACTION_VIEW).setData(Uri.parse(url)).putExtra(PINNED, true)
            val s = ShortcutInfo.Builder(ui, "site $url".take(400)).setShortLabel(name).setLongLabel(t.name.take(60)).setIcon(android.graphics.drawable.Icon.createWithAdaptiveBitmap(icon)).setIntent(open).build()
            if (runCatching { ui.getSystemService(ShortcutManager::class.java).requestPinShortcut(s, null) }.getOrDefault(false) != true) ui.say("Your home screen takes no websites")
        }
    }

    /** The picture may be asked for by the page at `of`. */
    private fun near(url: String, of: String) = Address.isWeb(url) && (!Address.atHome(url) || Address.atHome(of))
    private fun fetch(c: Context, url: String, of: String): Bitmap? = runCatching {
        val f = java.io.File.createTempFile("icon", null, c.cacheDir)
        try { Net.file(url, f, 3_000_000, { near(it, of) }, { true }); android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(f)) { d, i, _ ->
            d.allocator = android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE
            val share = 432f / maxOf(i.size.width, i.size.height); if (share < 1) d.setTargetSize((i.size.width * share).toInt().coerceAtLeast(1), (i.size.height * share).toInt().coerceAtLeast(1))
        } } finally { f.delete() }
    }.getOrNull()?.takeIf { it.width >= 32 && it.height >= 32 }

    /** Android cuts its own shape out of the middle two thirds. An icon that fills its square goes to the edges of that, one that is see-through stands on white; without any, it is the site's first letter. */
    private fun whole(c: Context, b: Bitmap?, name: String): Bitmap {
        val side = 432
        val out = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888); val to = Canvas(out)
        val p = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        if (b == null) {
            to.drawColor(Look.SURFACE)
            p.color = Look.ACCENT; p.textSize = side * .34f; p.typeface = Look.font(c, 600); p.textAlign = Paint.Align.CENTER
            to.drawText(name.trim().take(1).uppercase().ifEmpty { "·" }, side / 2f, side / 2f - (p.ascent() + p.descent()) / 2, p)
            return out
        }
        val edge = b.getPixel(b.width / 2, 1)
        val full = listOf(1 to 1, b.width - 2 to 1, 1 to b.height - 2, b.width - 2 to b.height - 2).all { (x, y) -> b.getPixel(x, y) ushr 24 > 250 }
        to.drawColor(if (full) edge or (0xFF shl 24) else 0xFFFFFFFF.toInt())
        val w = side * if (full) .67f else .44f
        val h = w * b.height / b.width
        to.drawBitmap(b, null, android.graphics.RectF((side - w) / 2, (side - h) / 2, (side + w) / 2, (side + h) / 2), p)
        return out
    }
}
