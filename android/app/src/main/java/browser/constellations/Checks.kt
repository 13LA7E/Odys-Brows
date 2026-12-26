package browser.constellations

import java.security.MessageDigest

/** Rules about passwords and their files, as on the desktop (`app/vault`, `password_check.rs`). No Android in here, so that it can be tested by itself. */
object Checks {
    /** Rows of a CSV file: quotes, doubled quotes, line breaks inside quotes. */
    fun csv(text: String): List<List<String>> {
        val rows = ArrayList<List<String>>()
        var row = ArrayList<String>()
        val field = StringBuilder()
        var quoted = false
        val t = text.removePrefix("\uFEFF")
        var i = 0
        fun cell() { row.add(field.toString()); field.clear() }
        while (i < t.length) {
            val c = t[i]
            if (quoted) { if (c == '"') { if (t.getOrNull(i + 1) == '"') { field.append('"'); i++ } else quoted = false } else field.append(c) }
            else when {
                c == '"' && field.isEmpty() -> quoted = true
                c == ',' -> cell()
                c == '\r' -> Unit
                c == '\n' -> { cell(); rows += row; row = ArrayList() }
                else -> field.append(c)
            }
            i++
        }
        if (field.isNotEmpty() || row.isNotEmpty()) { cell(); rows += row }
        return rows.filter { it.size > 1 || it[0].isNotEmpty() }
    }
    fun cell(s: String) = if (s.any { it in ",\"\r\n" }) "\"${s.replace("\"", "\"\"")}\"" else s

    class Row(val url: String, val name: String, val password: String)
    /** The logins in a file of any browser: its columns are found by their names. Null when it is no such file. */
    fun logins(text: String): List<Row>? {
        val rows = csv(text)
        val head = rows.firstOrNull()?.map { it.trim().lowercase() } ?: return null
        fun find(vararg names: String) = names.firstNotNullOfOrNull { n -> head.indexOf(n).takeIf { it >= 0 } }
        val url = find("url", "origin", "website", "site", "hostname", "name") ?: return null
        val pass = find("password") ?: return null
        val name = find("username", "login", "email", "user", "login_username")
        return rows.drop(1).take(5000).map { Row(it.getOrElse(url) { "" }.trim(), name?.let { i -> it.getOrElse(i) { "" } } ?: "", it.getOrElse(pass) { "" }) }.filter { it.password.isNotEmpty() && it.url.isNotEmpty() }
    }

    fun easy(p: String): Boolean {
        val kinds = listOf(p.any { it.isLowerCase() }, p.any { it.isUpperCase() }, p.any { it.isDigit() }, p.any { !it.isLetterOrDigit() }).count { it }
        return p.length < 8 || p.toSet().size < 5 || (p.length < 12 && kinds < 2)
    }
    fun sha1(p: String) = MessageDigest.getInstance("SHA-1").digest(p.toByteArray()).joinToString("") { "%02X".format(it) }
    /** How often the hash ending in `rest` was seen, by an answer of Have I Been Pwned. */
    fun seen(answer: String, rest: String) = answer.lineSequence().map { it.trim().split(':') }.find { it.size == 2 && it[0].equals(rest, true) }?.get(1)?.trim()?.toLongOrNull() ?: 0

    /** A password nobody guesses, without signs that look alike. */
    fun fresh(random: java.util.Random, length: Int = 18): String {
        val groups = listOf("abcdefghijkmnpqrstuvwxyz", "ABCDEFGHJKLMNPQRSTUVWXYZ", "23456789", "-_.!*+?")
        while (true) { val p = String(CharArray(length) { groups.joinToString("").let { a -> a[random.nextInt(a.length)] } }); if (groups.all { g -> p.any { it in g } }) return p }
    }
}
