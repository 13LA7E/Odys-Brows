package browser.constellations

import android.util.Base64
import org.json.JSONObject

// What the page menu can do with the page in front.

fun MainActivity.translate(tab: Tab) {
    val s = tab.session ?: return
    val from = tab.foreign ?: return
    say("Translating. The first time, the language is fetched")
    val work = s.sessionTranslation ?: return
    work.translate(from, Prefs.translateTo, null).accept({ }, { e -> android.util.Log.w("Constellations", "translate", e); say("This page could not be translated") })
}

/** The article on a quiet layer over the page: the desktop's own script (`app/shell/src/reading.js`). */
fun MainActivity.read(tab: Tab) = Engine.ask("read", "size" to Prefs.readingSize, "light" to Prefs.readingLight, wait = 8000) { a -> if (!a.optBoolean("ok")) say("The reading view can’t be shown here") else if (tab.session == null) Unit }

fun MainActivity.tools(tab: Tab) {
    val col = cards.column().apply { setPadding(0, dp(6), 0, dp(6)) }
    val site = Address.site(tab.url)
    fun item(icon: String, name: String, note: String = "", act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name, note) { cards.close(true); act() })
    fun switch(icon: String, name: String, on: Boolean, set: (Boolean) -> Unit) { val sw = Cards.Switch(this, on); lateinit var r: android.view.View; r = cards.item(Icon(this, icon, 20, Look.SOFT), name, right = sw, spoken = "$name, ${if (on) "on" else "off"}") { sw.on = !sw.on; r.contentDescription = "$name, ${if (sw.on) "on" else "off"}"; set(sw.on) }; col.addView(r) }
    switch(Look.SCREEN, "Desktop site", tab.desktop) { on -> Prefs.desktopSites = if (on) Prefs.desktopSites + site else Prefs.desktopSites - site; pages.look(tab); tab.session?.reload(); cards.close(true) }
    if (!tab.private) switch(Look.TRASH, "Forget this site after its last tab", site in Prefs.forgetSites) { on -> Prefs.forgetSites = if (on) Prefs.forgetSites + site else Prefs.forgetSites - site }
    item(Look.PRINT, "Print") { tab.session?.printPageContent() }
    item(Look.PAGE, "Save as PDF") {
        say("Making the PDF")
        tab.session?.saveAsPdf()?.accept({ s -> if (s != null) saveAs("${fileName(tab)}.pdf", "application/pdf") { out -> s.use { it.copyTo(out) } } }, { say("This page can’t be saved as a PDF") })
    }
    item(Look.PICTURE, "Save as a picture", "The whole page") {
        say("Taking the picture")
        Engine.ask("shot", wait = 30_000) { a ->
            val data = a.optString("picture").substringAfter("base64,", "")
            if (data.isEmpty()) say("This page can’t be taken as a picture") else { if (a.optBoolean("cut")) say("The page is very long: its beginning is saved"); saveAs("${fileName(tab)}.jpg", "image/jpeg") { it.write(Base64.decode(data, Base64.DEFAULT)) } }
        }
    }
    for ((x, a) in extensions.buttons.values) if (x.metaData.enabled) item(Look.PUZZLE, x.metaData.name ?: "Extension", a.badgeText ?: "") { a.click() }
    cards.open(col)
}

private fun fileName(tab: Tab) = Address.fileName("filename=\"${tab.name.replace(Regex("[\\\\/\"]"), " ").take(80)}\"", tab.url, null) { null }.let { if (it == "download") Address.site(tab.url) else it }.trimEnd('.')

/** Exchange rates for the bar: the two tables of the desktop (`app/shell/src/rates.rs`). What was typed is not part of the question. */
object Rates {
    private var known: Pair<Long, JSONObject>? = null
    fun latest(then: (JSONObject) -> Unit) {
        known?.takeIf { System.currentTimeMillis() - it.first < 6 * 3_600_000 }?.let { then(it.second); return }
        Net.aside({
            val bank = runCatching { bank(Net.text("https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml", most = 256 * 1024)) }.getOrNull()
            val wide = listOf("https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/eur.min.json", "https://latest.currency-api.pages.dev/v1/currencies/eur.min.json").firstNotNullOfOrNull { u -> runCatching { wide(Net.text(u, most = 256 * 1024)) }.getOrNull() }
            JSONObject().put("sets", org.json.JSONArray(listOfNotNull(bank, wide)))
        }) { r -> val o = r.getOrNull(); if (o != null && o.getJSONArray("sets").length() > 0) known = System.currentTimeMillis() to o; then(known?.second ?: JSONObject().put("sets", org.json.JSONArray())) }
    }
    private val day = Regex("\\d{4}-\\d\\d-\\d\\d")
    fun bank(xml: String): JSONObject? {
        val rates = JSONObject().put("EUR", 1.0)
        for (m in Regex("currency=['\"]([A-Z]{3})['\"]\\s+rate=['\"]([\\d.]+)['\"]").findAll(xml)) m.groupValues[2].toDoubleOrNull()?.takeIf { it > 0 }?.let { rates.put(m.groupValues[1], it) }
        val date = Regex("time=['\"]($day)['\"]").find(xml)?.groupValues?.get(1) ?: return null
        return if (rates.length() > 1) JSONObject().put("source", "European Central Bank").put("date", date).put("rates", rates) else null
    }
    fun wide(json: String): JSONObject? {
        val o = JSONObject(json); val eur = o.getJSONObject("eur"); val rates = JSONObject()
        for (k in eur.keys()) eur.optDouble(k).takeIf { it.isFinite() && it > 0 }?.let { rates.put(k.uppercase(), it) }
        return if (rates.length() > 1 && day.matches(o.optString("date"))) JSONObject().put("source", "Daily rates").put("date", o.getString("date")).put("rates", rates) else null
    }
}
