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
