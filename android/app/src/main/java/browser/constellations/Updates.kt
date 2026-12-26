package browser.constellations

import org.json.JSONArray

/** New versions of the app, from its releases on GitHub. Android itself checks that an update is signed with the same key. */
object Updates {
    private const val DAY = 86_400_000L
    /** `asked`: the owner wants to know, so also say when there is none. */
    fun look(ui: MainActivity, asked: Boolean) {
        if (!asked && (!Prefs.updateCheck || System.currentTimeMillis() - (Prefs.note("looked").toLongOrNull() ?: 0) < DAY)) return
        if (asked) ui.say("Looking")
        Net.aside({ newest(Net.text("https://api.github.com/repos/13LA7E/Odys-Brows/releases?per_page=60", mapOf("Accept" to "application/vnd.github+json"))) }) { r ->
            if (r.isFailure) { if (asked) ui.say("GitHub can’t be reached now"); return@aside }
            Prefs.note("looked", "${System.currentTimeMillis()}")
            val (version, file) = r.getOrNull() ?: Pair("", "")
            if (!newer(version, BuildConfig.VERSION_NAME)) { if (asked) ui.say("This is the newest version"); return@aside }
            if (!asked && Prefs.note("refused") == version) return@aside
            ui.cards.question("Version $version is there", "It is downloaded from GitHub. Android then asks whether to install it; your tabs and settings stay.", buttons = listOf("Not now" to { Prefs.note("refused", version) }, "Download" to { ui.fetchFile(file, "", false) }))
        }
    }
    /** The highest version among the releases for Android, and its file. */
    fun newest(json: String): Pair<String, String>? {
        val l = JSONArray(json)
        return (0 until l.length()).map { l.getJSONObject(it) }.filter { !it.optBoolean("draft") && it.optString("tag_name").startsWith("android-v") }.mapNotNull { o ->
            val files = o.optJSONArray("assets") ?: return@mapNotNull null
            (0 until files.length()).map { files.getJSONObject(it).optString("browser_download_url") }.find { it.endsWith(".apk") }?.let { o.optString("tag_name").removePrefix("android-v") to it }
        }.maxWithOrNull { a, b -> if (newer(a.first, b.first)) 1 else if (newer(b.first, a.first)) -1 else 0 }
    }
    fun newer(a: String, b: String): Boolean {
        val x = a.split('.', '-').map { it.toIntOrNull() ?: 0 }; val y = b.split('.', '-').map { it.toIntOrNull() ?: 0 }
        for (i in 0 until maxOf(x.size, y.size)) { val d = x.getOrElse(i) { 0 } - y.getOrElse(i) { 0 }; if (d != 0) return d > 0 }
        return false
    }
}
