package browser.constellations

import java.net.URLEncoder

/** What is typed, and how an address is shown. No Android in here, so that it can be tested by itself. */
object Address {
    const val SEARCH = "https://duckduckgo.com/?q="
    private val scheme = Regex("^([a-zA-Z][a-zA-Z0-9+.-]*):(.*)$", RegexOption.DOT_MATCHES_ALL)
    private val name = Regex("^([\\p{L}\\p{N}_]([\\p{L}\\p{N}_-]*[\\p{L}\\p{N}_])?\\.)+(\\p{L}{2,}|xn--[a-zA-Z0-9-]+)\\.?$")
    private val number = Regex("^(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})$")

    fun search(words: String) = SEARCH + URLEncoder.encode(words.trim(), "UTF-8")

    /** The address meant by what is typed, or null when it is something to search for. */
    fun of(typed: String): String? {
        val t = typed.trim()
        if (t.isEmpty() || t.any { it.isWhitespace() }) return null
        if (t.startsWith("http://", true) || t.startsWith("https://", true)) return if (host(t).isEmpty()) null else t
        val rest = t.substringBefore('/').substringBefore('?').substringBefore('#')
        if ('@' in rest) return null
        val host = rest.substringBefore(':')
        val port = rest.substringAfter(':', "")
        if (':' in rest && (port.isEmpty() || port.any { !it.isDigit() } || port.toInt() > 65535)) return null
        val ip = number.matchEntire(host)
        if (ip != null) return if (ip.groupValues.drop(1).all { it.toInt() < 256 }) "http://$t" else null
        if (host.equals("localhost", true)) return "http://$t"
        return if (name.matches(host)) "https://$t" else null
    }

    /** Only these may be opened from outside the app or by a page. */
    fun isWeb(url: String) = url.startsWith("http://", true) || url.startsWith("https://", true)

    fun schemeOf(url: String) = scheme.matchEntire(url)?.groupValues?.get(1)?.lowercase() ?: ""

    fun host(url: String): String {
        if (!isWeb(url)) return ""
        val part = url.substringAfter("://").split('/', '?', '#', '\\').first().substringAfterLast('@')
        return (if (part.startsWith("[")) part.substringBefore(']') + "]" else part.substringBefore(':')).lowercase()
    }

    /** The site as shown: without "www.". */
    fun site(url: String) = host(url).removePrefix("www.")

    fun path(url: String): String {
        if (!isWeb(url)) return ""
        val after = url.substringAfter("://")
        val at = after.indexOfFirst { it == '/' || it == '?' || it == '#' }
        return if (at < 0 || after.substring(at) == "/") "" else after.substring(at)
    }

    /** A name for a file from outside: no folders, nothing hidden, nothing a file system chokes on. */
    fun fileName(disposition: String?, url: String, type: String?, ending: (String) -> String?): String {
        val star = Regex("filename\\*\\s*=\\s*([\\w-]+)'[^']*'([^;]+)", RegexOption.IGNORE_CASE).find(disposition ?: "")
        val plain = Regex("filename\\s*=\\s*(\"((?:[^\"\\\\]|\\\\.)*)\"|[^;]+)", RegexOption.IGNORE_CASE).find(disposition ?: "")
        val raw = star?.let { runCatching { java.net.URLDecoder.decode(it.groupValues[2].trim().replace("+", "%2B"), it.groupValues[1]) }.getOrNull() }
            ?: plain?.let { it.groupValues[2].ifEmpty { it.groupValues[1] }.trim().trim('"') }
            ?: runCatching { java.net.URLDecoder.decode(url.substringBefore('?').substringBefore('#').substringAfterLast('/').replace("+", "%2B"), "UTF-8") }.getOrNull()
            ?: ""
        // Signs that turn the reading direction can make "exe" look like "pdf".
        var n = raw.replace('\\', '/').substringAfterLast('/').filter { it >= ' ' && it !in "\u007f<>:\"|?*" && Character.getType(it) != Character.FORMAT.toInt() }.trim().trimStart('.')
        if (n.isBlank()) n = "download"
        if ('.' !in n) type?.let(ending)?.let { n = "$n.$it" }
        if (n.length > 120) { val e = n.substringAfterLast('.', "").take(12); n = n.take(if (e.isEmpty()) 120 else 119 - e.length) + if (e.isEmpty()) "" else ".$e" }
        return n
    }
}
