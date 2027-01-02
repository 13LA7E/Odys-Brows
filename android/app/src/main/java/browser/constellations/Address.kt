package browser.constellations

/** What is typed, and how an address is shown. No Android in here, so that it can be tested by itself. */
object Address {
    private val scheme = Regex("^([a-zA-Z][a-zA-Z0-9+.-]*):(.*)$", RegexOption.DOT_MATCHES_ALL)
    private val name = Regex("^([\\p{L}\\p{N}_]([\\p{L}\\p{N}_-]*[\\p{L}\\p{N}_])?\\.)+(\\p{L}{2,}|xn--[a-zA-Z0-9-]+)\\.?$")
    private val number = Regex("^(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})$")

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

    /** An address of this phone or its network, by what is written there. A page on the web has nothing to say about those. */
    fun atHome(url: String): Boolean {
        // As the engine reads it: full-width letters are letters, and what is written with % is hidden on purpose.
        val h = java.text.Normalizer.normalize(host(url), java.text.Normalizer.Form.NFKC).replace('\u3002', '.').trim('[', ']').trimEnd('.')
        if ('%' in h) return true
        if (h == "localhost" || h.isEmpty() || listOf(".localhost", ".local", ".internal", ".lan").any { h.endsWith(it) }) return true
        if (':' in h) return h.any { it !in "0123456789abcdef:." } || runCatching { homeIp(java.net.InetAddress.getByName(h)) }.getOrDefault(true)
        val parts = number.matchEntire(h)?.groupValues?.drop(1)
        // Other ways to write a number; 012 is ten.
        if (parts == null || parts.any { it.length > 1 && it[0] == '0' }) return Regex("(0x[0-9a-f]*|\\d+)(\\.(0x[0-9a-f]*|\\d+))*").matches(h)
        return parts.any { it.toInt() > 255 } || homeIp(java.net.InetAddress.getByName(h))
    }

    private fun homeIp(ip: java.net.InetAddress): Boolean {
        val b = ip.address; val a = b[0].toInt() and 255
        return ip.isLoopbackAddress || ip.isAnyLocalAddress || ip.isLinkLocalAddress || ip.isSiteLocalAddress || if (b.size == 4) a == 0 || a == 100 && b[1].toInt() and 0xC0 == 64 else a and 0xFE == 0xFC
    }

    /** The same by what its name leads to. Asks for it, so never on the main thread. */
    fun leadsHome(url: String) = atHome(url) || runCatching { java.net.InetAddress.getAllByName(host(url).trim('[', ']')).any(::homeIp) }.getOrDefault(false)

    /** Scheme, name and port: what one server is to another. */
    fun origin(url: String) = runCatching { java.net.URL(url).let { "${it.protocol}://${it.host}:${if (it.port < 0) it.defaultPort else it.port}".lowercase() } }.getOrDefault("")

    fun schemeOf(url: String) = scheme.matchEntire(url)?.groupValues?.get(1)?.lowercase() ?: ""

    fun host(url: String): String {
        if (!isWeb(url)) return ""
        val part = url.substringAfter("://").split('/', '?', '#', '\\').first().substringAfterLast('@')
        return (if (part.startsWith("[")) part.substringBefore(']') + "]" else part.substringBefore(':')).lowercase()
    }

    /** The site as shown: without "www.". */
    fun site(url: String) = host(url).removePrefix("www.")

    /**
     * A site's name for the small bar: "YouTube" for youtube.com, "Example" for example.com. It comes from the address alone,
     * as a page could give itself any name. Where a name could mislead, the site is written out as `site` does.
     */
    fun name(url: String): String {
        val site = site(url)
        val parts = site.split('.')
        if (parts.size < 2 || !url.startsWith("https:") || parts.any { it.startsWith("xn--") } || site.any { it.code > 127 } || parts.last().all { it.isDigit() } || SHARED.any { site == it || site.endsWith(".$it") }) return site
        val two = parts.size > 2 && parts.last().length == 2 && parts[parts.size - 2] in SECOND // example.co.uk
        val own = parts.takeLast(if (two) 3 else 2)
        val label = own[0]
        NAMES[own.joinToString(".")]?.let { return it }
        // Another address with a known name in it is not that site.
        return if (label.length < 2 || NAMES.keys.any { it.substringBefore('.') in label.split('-') }) site else label.replaceFirstChar { it.uppercaseChar() }
    }
    private val SECOND = setOf("co", "com", "org", "net", "gov", "ac", "edu", "or", "ne", "go", "gob", "gouv", "gv", "nom", "ltd", "plc", "sch", "mil", "id", "web")
    /** Under these anyone can have a page of their own. */
    private val SHARED = setOf("github.io", "gitlab.io", "pages.dev", "workers.dev", "vercel.app", "netlify.app", "web.app", "firebaseapp.com", "herokuapp.com", "onrender.com", "fly.dev", "glitch.me", "repl.co", "replit.app", "blogspot.com", "wordpress.com", "wixsite.com", "weebly.com", "tumblr.com",
        "sites.google.com", "forms.gle", "azurewebsites.net", "amazonaws.com", "cloudfront.net", "trycloudflare.com", "ngrok.io", "ngrok-free.app", "duckdns.org", "myshopify.com", "webflow.io", "framer.app", "carrd.co", "neocities.org", "surge.sh", "r2.dev", "notion.site", "altervista.org", "000webhostapp.com")
    private val NAMES = mapOf("youtube.com" to "YouTube", "youtu.be" to "YouTube", "google.com" to "Google", "google.de" to "Google", "google.co.uk" to "Google", "github.com" to "GitHub", "gitlab.com" to "GitLab", "linkedin.com" to "LinkedIn", "paypal.com" to "PayPal", "whatsapp.com" to "WhatsApp", "tiktok.com" to "TikTok",
        "facebook.com" to "Facebook", "instagram.com" to "Instagram", "netflix.com" to "Netflix", "amazon.com" to "Amazon", "amazon.de" to "Amazon", "amazon.co.uk" to "Amazon", "apple.com" to "Apple", "microsoft.com" to "Microsoft", "live.com" to "Microsoft", "office.com" to "Microsoft", "twitter.com" to "Twitter", "x.com" to "X", "t.me" to "Telegram", "telegram.org" to "Telegram",
        "duckduckgo.com" to "DuckDuckGo", "stackoverflow.com" to "Stack Overflow", "ebay.com" to "eBay", "ebay.de" to "eBay", "imdb.com" to "IMDb", "bbc.com" to "BBC", "bbc.co.uk" to "BBC", "cnn.com" to "CNN", "nytimes.com" to "NY Times", "theguardian.com" to "The Guardian", "openai.com" to "OpenAI", "chatgpt.com" to "ChatGPT", "soundcloud.com" to "SoundCloud",
        "primevideo.com" to "Prime Video", "disneyplus.com" to "Disney+", "aliexpress.com" to "AliExpress", "steampowered.com" to "Steam", "wikipedia.org" to "Wikipedia", "reddit.com" to "Reddit", "spotify.com" to "Spotify", "discord.com" to "Discord", "twitch.tv" to "Twitch", "pinterest.com" to "Pinterest", "claude.ai" to "Claude", "booking.com" to "Booking.com", "dw.com" to "DW", "web.de" to "WEB.DE", "gmx.net" to "GMX", "dhl.com" to "DHL", "dhl.de" to "DHL")

    fun path(url: String): String {
        if (!isWeb(url)) return ""
        val after = url.substringAfter("://")
        val at = after.indexOfFirst { it == '/' || it == '?' || it == '#' }
        return if (at < 0 || after.substring(at) == "/") "" else after.substring(at)
    }

    /**
     * Brave Search adds the id of a conversation to a search, and forgets that after a day. Opened again, the page then drops the
     * search as well. The same search without the id, when that has just happened on the way from `was` to `now`.
     */
    fun searchAgain(was: String, now: String): String? {
        if (host(was) != "search.brave.com" || host(now) != "search.brave.com") return null
        fun parts(url: String) = url.substringBefore('#').substringAfter('?', "").split('&').filter { it.isNotEmpty() }
        val had = parts(was)
        if (had.none { it.startsWith("conversation=") } || had.none { it.startsWith("q=") && it.length > 2 } || parts(now).any { it.startsWith("q=") }) return null
        return was.substringBefore('?') + "?" + had.filter { !it.startsWith("conversation=") }.joinToString("&")
    }

    fun isPage(type: String?) = type?.substringBefore(';')?.trim()?.lowercase() in setOf("text/html", "application/xhtml+xml")

    /** Endings of programs on a web server. */
    val SCRIPTS = setOf("php", "php3", "php4", "php5", "php7", "phtml", "asp", "aspx", "ashx", "axd", "jsp", "jspx", "cgi", "fcgi", "cfm", "do", "action", "pl", "py", "rb")
    private val PLAYS = setOf("mp4", "m4v", "mov", "webm", "mkv", "avi", "3gp", "3g2", "ts", "mts", "m2ts", "flv", "wmv", "mpg", "mpeg", "ogv", "mp3", "m4a", "m4b", "aac", "ogg", "oga", "opus", "wav", "flac", "mid", "midi", "amr", "weba", "wma")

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
        val real = type?.takeIf { it != "application/octet-stream" }?.let(ending)
        val end = n.substringAfterLast('.', "").lowercase()
        if ('.' !in n) (real ?: type?.let(ending))?.let { n = "$n.$it" }
        // "get.php" is the program on the site that hands the file out, not the file.
        else if (end in SCRIPTS && real != null && type != "text/html" && type != "application/xhtml+xml") n = "${n.substringBeforeLast('.')}.$real"
        else if (real != null && (type.startsWith("video/") || type.startsWith("audio/")) && end !in PLAYS) n = "$n.$real"
        if (n.length > 120) { val e = n.substringAfterLast('.', "").take(12); n = n.take(if (e.isEmpty()) 120 else 119 - e.length) + if (e.isEmpty()) "" else ".$e" }
        return n
    }
}
