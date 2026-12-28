package browser.constellations

import java.io.InputStream
import java.security.MessageDigest

/** What can be said about a file without a virus scanner, which Android gives no app. No Android in here, so that it can be tested by itself. */
object Files {
    /** Endings of files that can run programs, on whatever computer. */
    val RUNS = setOf("apk", "apks", "xapk", "aab", "exe", "msi", "bat", "cmd", "com", "scr", "ps1", "vbs", "js", "jse", "wsf", "hta", "jar", "lnk", "reg", "dll", "sh", "run", "deb", "rpm", "appimage", "dmg", "pkg", "app", "iso", "img", "docm", "xlsm", "pptm", "url", "desktop")

    /** Which of the folders in Downloads a file belongs in; "" for none. */
    fun group(name: String, type: String): String {
        val end = name.substringAfterLast('.', "").lowercase()
        return when {
            type.startsWith("image/") -> "Pictures"
            type.startsWith("video/") -> "Videos"
            type.startsWith("audio/") || type == "application/ogg" -> "Music"
            end in setOf("zip", "rar", "7z", "gz", "tar", "xz", "bz2") -> "Archives"
            end in RUNS -> "Programs"
            end in setOf("pdf", "doc", "docx", "odt", "xls", "xlsx", "ods", "ppt", "pptx", "odp", "txt", "epub", "csv", "rtf", "md") -> "Documents"
            else -> ""
        }
    }

    class Found(val sha256: String, val start: ByteArray)

    fun read(from: InputStream): Found {
        val hash = MessageDigest.getInstance("SHA-256")
        val start = java.io.ByteArrayOutputStream()
        val b = ByteArray(1 shl 16)
        while (true) { val n = from.read(b); if (n < 0) break; hash.update(b, 0, n); if (start.size() < 4096) start.write(b, 0, minOf(n, 4096 - start.size())) }
        return Found(hash.digest().joinToString("") { "%02x".format(it) }, start.toByteArray())
    }

    /** The ending that a film, a sound or a picture should have, by its first bytes; "" when those say nothing. "html" is a page. */
    fun real(start: ByteArray): String {
        fun begins(vararg b: Int) = start.size >= b.size && b.indices.all { start[it] == b[it].toByte() }
        fun says(at: Int, words: String) = start.size >= at + words.length && words.indices.all { start[at + it] == words[it].code.toByte() }
        return when {
            says(4, "ftyp") -> String(start, 8, minOf(4, (start.size - 8).coerceAtLeast(0)), Charsets.ISO_8859_1).let { b -> when { b.startsWith("M4A") || b.startsWith("M4B") -> "m4a"; b.startsWith("qt") -> "mov"; b.startsWith("3g") -> "3gp"; b.startsWith("avi") -> "avif"; b.startsWith("hei") || b == "mif1" -> "heic"; else -> "mp4" } }
            begins(0x1A, 0x45, 0xDF, 0xA3) -> if ("webm" in String(start, 0, minOf(start.size, 80), Charsets.ISO_8859_1)) "webm" else "mkv"
            says(0, "OggS") -> "ogg"
            says(0, "fLaC") -> "flac"
            says(0, "ID3") || begins(0xFF, 0xFB) || begins(0xFF, 0xF3) || begins(0xFF, 0xF2) -> "mp3"
            says(0, "RIFF") -> if (says(8, "WAVE")) "wav" else if (says(8, "AVI ")) "avi" else if (says(8, "WEBP")) "webp" else ""
            says(0, "FLV") -> "flv"
            begins(0xFF, 0xD8, 0xFF) -> "jpg"
            begins(0x89, 0x50, 0x4E, 0x47) -> "png"
            says(0, "GIF8") -> "gif"
            says(0, "%PDF-") -> "pdf"
            start.size > 376 && start[0].toInt() == 0x47 && start[188].toInt() == 0x47 && start[376].toInt() == 0x47 -> "ts"
            String(start, 0, minOf(start.size, 300), Charsets.ISO_8859_1).trimStart('\u00EF', '\u00BB', '\u00BF', ' ', '\n', '\r', '\t').lowercase().let { it.startsWith("<!doctype html") || it.startsWith("<html") } -> "html"
            else -> ""
        }
    }
    /** The better name for a file whose name says nothing about what it is; null when it can stay. */
    fun better(name: String, start: ByteArray): String? {
        val end = name.substringAfterLast('.', "").lowercase()
        val real = real(start).takeIf { it.isNotEmpty() && it != "html" } ?: return null
        // "mp4" is also what a film is called whose site doesn't say its kind.
        if (end !in Address.SCRIPTS && end !in setOf("", "bin", "tmp", "part", "file", "download") && !(end == "mp4" && real in setOf("webm", "mkv", "flv", "avi", "ts"))) return null
        return (if (end.isEmpty()) name.trimEnd('.') else name.substringBeforeLast('.')).ifEmpty { "file" } + ".$real"
    }

    /** A warning when a file is a program but its name says it is something else. */
    fun kind(start: ByteArray, name: String): String? {
        fun begins(vararg b: Int) = start.size >= b.size && b.indices.all { start[it] == b[it].toByte() }
        val end = name.substringAfterLast('.', "").lowercase()
        val what = when {
            begins(0x4D, 0x5A) -> "a Windows program"
            begins(0x7F, 0x45, 0x4C, 0x46) -> "a Linux program"
            begins(0x23, 0x21) && end !in setOf("txt", "py", "pl", "rb", "md") -> "a script"
            begins(0x50, 0x4B, 3, 4) && String(start, Charsets.ISO_8859_1).let { "AndroidManifest.xml" in it || "classes.dex" in it } -> "an Android app"
            else -> return null
        }
        if (end in RUNS || end in setOf("bin", "so", "sys", "zip", "")) return null
        return "This is $what, though its name ends in .$end. Don’t open it."
    }

    /** The harmless file that virus scanners are tested with. */
    fun isTest(start: ByteArray) = ("EICAR-STANDARD-" + "ANTIVIRUS-TEST-FILE") in String(start.copyOf(minOf(start.size, 200)), Charsets.ISO_8859_1)

    /**
     * How many of a hundred virus scanners know a file with this SHA-256 as harmful, by Team Cymru's Malware Hash
     * Registry; 0 when it is not listed, null when nobody answers. It is asked through an encrypted name lookup.
     */
    fun known(sha256: String, get: (String) -> String?): Int? {
        require(sha256.length == 64)
        return answer(get("https://cloudflare-dns.com/dns-query?name=${sha256.take(32)}.${sha256.drop(32)}.hash.cymru.com&type=TXT") ?: return null)
    }
    fun answer(json: String): Int? {
        val status = Regex("\"Status\"\\s*:\\s*(\\d+)").find(json)?.groupValues?.get(1)?.toInt() ?: return null
        if (status == 3) return 0
        if (status != 0) return null
        return Regex("\"data\"\\s*:\\s*\"\\\\\"\\d+ (\\d+)\\\\\"\"").find(json)?.groupValues?.get(1)?.toInt() ?: 0
    }
}
