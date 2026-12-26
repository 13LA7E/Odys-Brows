package browser.constellations

import org.mozilla.geckoview.Autocomplete
import org.mozilla.geckoview.GeckoResult

// Saved passwords: the page about them, and filling them in.

/** What the engine asks for when a page has a sign-in form. It gets the names; the password comes only with your fingerprint. */
class Offers(private val vault: Vault) : Autocomplete.StorageDelegate {
    override fun onLoginFetch(domain: String): GeckoResult<Array<Autocomplete.LoginEntry>> = GeckoResult.fromValue(
        if (!Prefs.fillPasswords) emptyArray() else vault.of(domain).map { Autocomplete.LoginEntry.Builder().guid("${it.id}").origin(it.origin).formActionOrigin("").username(it.name).password(LOCKED).build() }.toTypedArray())
    override fun onLoginFetch(): GeckoResult<Array<Autocomplete.LoginEntry>> = GeckoResult.fromValue(emptyArray())
    companion object { const val LOCKED = "locked" }
}

fun MainActivity.passwordsPage() {
    secret(true)
    sheets.open("Passwords", { secret(false) }) {
        if (!vault.possible(this@passwordsPage)) { words("Passwords are locked with your screen lock. Set a PIN, a pattern or a fingerprint in Android’s settings first."); link("Android’s security settings", "", Look.LOCK) { start(android.content.Intent(android.provider.Settings.ACTION_SECURITY_SETTINGS)) }; return@open }
        val all = vault.all()
        lateinit var list: Sheet
        fun fill(typed: String) {
            list.removeAllViews()
            val some = all.filter { typed.lowercase() in "${it.origin} ${it.name}".lowercase() }
            for (l in some) list.row(l.site, l.name.ifEmpty { "No name" }, Icon(context, Look.KEY, 20, Look.SOFT), act = { login(l) })
            if (some.isEmpty()) list.words(if (all.isEmpty()) "None yet. When you sign in somewhere, the browser offers to keep the password here." else "Nothing found.")
        }
        if (all.size > 6) field("", "Search passwords", "") { fill(it) }
        list = part(); fill("")
        group("More")
        link("Add a password", "", Look.PLUS) { change(null) }
        if (all.isNotEmpty()) link("Check them", "Weak ones, repeated ones, and those known from leaks.", Look.SHIELD) { checkUp() }
        switch("Offer to save", "", Prefs.savePasswords) { Prefs.savePasswords = it }
        switch("Offer to fill in", "The page gets a password only after your fingerprint or screen lock.", Prefs.fillPasswords) { Prefs.fillPasswords = it }
        link("Import", "The passwords file (CSV) of any browser.", Look.SAVE) { pickFiles(arrayOf("*/*"), false) { f -> f.firstOrNull()?.let { uri ->
            val t = readText(uri, 10_000_000)
            if (t == null) say("That file can’t be read") else { say("Reading the passwords"); Net.aside({ vault.bring(t) }) { r -> val n = r.getOrNull(); say(if (n == null) "That is no passwords file" else "$n ${if (n == 1) "password" else "passwords"} added. Now delete that file"); if (sheets.top == "Passwords") sheets.refresh() } }
        } } }
        if (all.isNotEmpty()) link("Export", "A file with all of them in plain text. A backup is safer.", Look.SHARE) {
            cards.question("Save all passwords as plain text?", "Anyone who gets that file can read them. Delete it as soon as you no longer need it.", buttons = listOf("Cancel" to {}, "Go on" to { vault.unlock(this@passwordsPage, "Export the passwords") { ok -> if (ok) Net.aside({ vault.file() }) { r -> r.getOrNull()?.let { t -> saveAs("passwords.csv", "text/csv") { it.write(t.toByteArray()) } } ?: say("They could not be opened") } } }))
        }
        for (site in Prefs.neverSave.sorted()) switch(site, "Its passwords are never asked about.", true) { on -> Prefs.neverSave = if (on) Prefs.neverSave + site else Prefs.neverSave - site }
        words("Locked by a key that Android keeps in the phone’s secure hardware. If you turn the screen lock off, Android deletes that key and the passwords can’t be opened again: keep a backup.", 13f)
    }
}

/** While passwords are on the screen, it is in no screenshot and not in the list of open apps. */
private fun MainActivity.login(l: Login) = vault.unlock(this, "Show the password for ${l.site}") { ok ->
    if (!ok) return@unlock
    val p = vault.open(l)
    if (p == null) { cards.question("This password can’t be opened", "Android has deleted its key, which happens when the screen lock is turned off. Only a backup brings it back.", buttons = listOf("Delete it" to { vault.remove(l); sheets.refresh() }, "Close" to {})); return@unlock }
    val col = cards.column()
    col.addView(text(l.site, 15f, Look.TEXT, 500).apply { setPadding(dp(18), dp(18), dp(18), 0) })
    col.addView(text(l.name.ifEmpty { "No name" }, 13f, Look.MUTED).apply { setPadding(dp(18), dp(4), dp(18), dp(10)) })
    col.addView(text(p, 18f, Look.STRONG, oneLine = false).apply { setPadding(dp(18), 0, dp(18), dp(10)); letterSpacing = .04f; typeface = android.graphics.Typeface.MONOSPACE })
    fun item(icon: String, name: String, act: () -> Unit) = col.addView(cards.item(Icon(this, icon, 20, Look.SOFT), name) { cards.close(true); act() })
    item(Look.COPY, "Copy the password") { copy(p, true) }
    if (l.name.isNotEmpty()) item(Look.COPY, "Copy the name") { copy(l.name) }
    item(Look.GLOBE, "Open the site") { visit(l.origin) }
    item(Look.TUNE, "Change") { change(l, p) }
    item(Look.TRASH, "Delete") { cards.question("Delete this password?", "${l.site}, ${l.name}", buttons = listOf("Cancel" to {}, "Delete" to { vault.remove(l); sheets.refresh() })) }
    cards.open(col)
}

private fun MainActivity.change(l: Login?, now: String = "") {
    val site = cards.field("Site, such as example.com", l?.origin ?: "").apply { inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_URI }
    val name = cards.field("Name or e-mail", l?.name ?: "")
    val word = cards.field("Password", now.ifEmpty { if (l == null) Checks.fresh(java.security.SecureRandom()) else "" }).apply { inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD }
    cards.question(if (l == null) "Add a password" else "Change the password", if (l == null) "The one filled in is new and hard to guess." else "", listOf(site, name, word), listOf("Cancel" to {}, "Save" to {
        val o = Vault.origin(site.text.toString().trim())
        if (o == null || word.text.isEmpty()) say("It needs a site and a password") else { if (l != null && (l.origin != o || l.name != name.text.toString().trim())) vault.remove(l); Net.aside({ vault.save(o, name.text.toString().trim(), word.text.toString()) }) { r -> if (r.isFailure) say("It could not be saved"); if (sheets.isOpen) sheets.refresh() } }
    }))
}

private fun MainActivity.checkUp() = vault.unlock(this, "Check the passwords") { ok ->
    if (!ok) return@unlock
    say("Checking")
    Net.aside({
        class One(val l: Login, val hash: String, val easy: Boolean)
        val all = vault.all().mapNotNull { l -> vault.open(l)?.let { One(l, Checks.sha1(it), Checks.easy(it)) } }
        val sites = all.groupBy { it.hash }.mapValues { g -> g.value.map { it.l.site }.toSet().size }
        // Only the first five characters of the hash are sent, and the answer is padded.
        val answers = runCatching { all.map { it.hash.take(5) }.toSet().associateWith { Net.text("https://api.pwnedpasswords.com/range/$it", mapOf("Add-Padding" to "true")) } }.getOrNull()
        (answers != null) to all.map { o -> Triple(o.l, listOfNotNull(answers?.let { a -> Checks.seen(a.getValue(o.hash.take(5)), o.hash.drop(5)).takeIf { it > 0 }?.let { "Known from leaks: change it" } }, if (sites.getValue(o.hash) > 1) "Used on ${sites.getValue(o.hash)} sites" else null, if (o.easy) "Easy to guess" else null), all.size) }
    }) { r ->
        val (asked, found) = r.getOrNull() ?: return@aside say("They could not be checked")
        val bad = found.filter { it.second.isNotEmpty() }.sortedByDescending { "leaks" in it.second[0] }
        sheets.open("Password check") {
            words(if (bad.isEmpty()) "Nothing wrong with your ${found.size} passwords." else "${bad.size} of ${found.size} need attention.", 15f, Look.TEXT)
            if (!asked) words("The list of leaked passwords can’t be reached now.", color = Look.WARN)
            for ((l, why) in bad) row(l.site, "${l.name}\n${why.joinToString(". ")}", Icon(context, Look.KEY, 20, if ("leaks" in why[0]) Look.DANGER else Look.WARN), act = { login(l) })
            words("For leaks, the first five characters of a scrambled form (SHA-1) of each password are sent to Have I Been Pwned. The comparison is made on this phone.", 13f)
        }
    }
}
