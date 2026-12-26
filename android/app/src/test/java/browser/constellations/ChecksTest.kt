package browser.constellations

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class ChecksTest {
    @Test fun kindsOfFiles() {
        val kinds = listOf(Triple("a.mp4", "video/mp4", "Videos"), Triple("a.mp3", "audio/mpeg", "Music"), Triple("a.jpg", "image/jpeg", "Pictures"), Triple("a.PDF", "application/pdf", "Documents"),
            Triple("a.zip", "application/zip", "Archives"), Triple("a.apk", "application/vnd.android.package-archive", "Programs"), Triple("a", "application/octet-stream", ""), Triple("a.mp4.exe", "application/octet-stream", "Programs"))
        for ((name, type, group) in kinds) assertEquals(name, group, Files.group(name, type))
    }

    @Test fun lengthsAreReadable() { assertEquals("0:07", clock(7_400)); assertEquals("12:00", clock(720_000)); assertEquals("1:02:40", clock(3_760_000)); assertEquals("0:00", clock(-5)) }

    @Test fun passwordFilesOfOtherBrowsers() {
        val chrome = "\uFEFFname,url,username,password,note\r\nx,https://x.example/login,me,\"a,\"\"b\"\"\nc\",\r\n,,,,\r\n"
        val l = Checks.logins(chrome)!!
        assertEquals(1, l.size)
        assertEquals("a,\"b\"\nc", l[0].password); assertEquals("me", l[0].name)
        val firefox = "\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://y.example\",\"you\",\"p\",\n"
        assertEquals("https://y.example", Checks.logins(firefox)!![0].url)
        assertNull(Checks.logins("a,b\n1,2\n")); assertNull(Checks.logins(""))
        assertEquals("\"a,\"\"b\"\"\nc\"", Checks.cell("a,\"b\"\nc"))
        assertEquals(listOf(listOf("a", "")), Checks.csv("a,"))
    }

    @Test fun weakPasswords() {
        for (p in listOf("", "abc123!", "password", "1234567890", "aaaaaaaaaaaaaaa")) assertTrue(p, Checks.easy(p))
        for (p in listOf("Tr0ub4dor&3", "correct horse battery staple", "zugspitzebahnhof")) assertFalse(p, Checks.easy(p))
        repeat(50) { assertFalse(Checks.easy(Checks.fresh(java.util.Random(it.toLong())))) }
    }

    @Test fun leaks() {
        val h = Checks.sha1("password")
        assertEquals("5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8", h)
        assertEquals(52, Checks.seen("003D68EB55068C33ACE09247EE4C639306B:29\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD8:52\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD9:0\r\n", h.drop(5)))
        assertEquals(0, Checks.seen("", h.drop(5)))
    }

    @Test fun originsOfLogins() {
        assertEquals("https://a.org", Vault.origin("a.org/login")); assertEquals("http://a.org:81", Vault.origin("http://me@A.org:81/x"))
        assertNull(Vault.origin("two words")); assertNull(Vault.origin("ftp://a.org"))
    }

    @Test fun programsInDisguise() {
        assertNotNull(Files.kind("MZ\u0090".toByteArray(Charsets.ISO_8859_1), "photo.jpg")); assertNull(Files.kind("MZ".toByteArray(), "setup.exe"))
        assertNotNull(Files.kind("PK\u0003\u0004..AndroidManifest.xml".toByteArray(), "film.mp4")); assertNull(Files.kind("PK\u0003\u0004..word/".toByteArray(), "a.docx"))
        assertNull(Files.kind("#!/bin/sh".toByteArray(), "notes.txt")); assertNull(Files.kind(ByteArray(0), ""))
        assertEquals("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855", Files.read(ByteArray(0).inputStream()).sha256)
    }

    @Test fun harmfulFilesByName() {
        var asked = ""
        val sha = "275a021bbfb6489e54d471899f7db9d1663fc695ec2fe2a2c4538aabf651fd0f"
        assertEquals(100, Files.known(sha) { asked = it; """{"Status":0,"Answer":[{"name":"x","type":16,"TTL":1,"data":"\"1700000000 100\""}]}""" })
        assertTrue(asked.contains("name=${sha.take(32)}.${sha.drop(32)}.hash.cymru.com&"))
        assertEquals(0, Files.known(sha) { """{"Status":3}""" }); assertNull(Files.known(sha) { null }); assertNull(Files.known(sha) { """{"Status":2}""" }); assertNull(Files.known(sha) { "<html>" })
    }

    @Test fun backupsOpenOnlyWithTheirPassword() {
        val file = Backup.lock("{\"a\":\"s3cret\"}", "correct horse", 1000)
        assertEquals("{\"a\":\"s3cret\"}", Backup.open(file, "correct horse")); assertNull(Backup.open(file, "correct horsf"))
        assertFalse(String(file, Charsets.ISO_8859_1).contains("s3cret"))
        for (at in listOf(15, 45, file.size - 1)) assertNull(Backup.open(file.copyOf().also { it[at] = (it[at] + 1).toByte() }, "correct horse"))
        assertThrows(IllegalArgumentException::class.java) { Backup.open(ByteArray(100), "x") }
        assertArrayEquals("CNSTBKP1".toByteArray(), file.copyOf(8))
    }

    /** `desktop.backup` was made by the desktop's own code (`app/shell/src/backup.rs`); nothing in it is real. */
    @Test fun aBackupOfTheDesktopOpens() {
        val text = Backup.open(javaClass.getResourceAsStream("/desktop.backup")!!.readBytes(), "a long password")!!
        assertTrue(text, text.contains("\"url\":\"https://stars.example/\"") && text.contains("captain,s3cret-Star"))
        // The other way round is tried by hand: see android/README.md.
        java.io.File("build/phone.backup").writeBytes(Backup.lock("{\"phone\":{\"accent\":\"Rose\"},\"bookmarks\":[{\"url\":\"https://stars.example/\",\"title\":\"Stars\",\"folder\":\"\"}]}", "a long password"))
    }

    @Test fun versions() {
        assertTrue(Updates.newer("0.0.10", "0.0.9")); assertFalse(Updates.newer("0.0.3", "0.0.3")); assertFalse(Updates.newer("0.0.3", "0.1")); assertTrue(Updates.newer("1", "0.9.9"))
    }

    @Test fun whereUpdatesComeFrom() {
        for (u in listOf("https://github.com/13LA7E/Odys-Brows/releases/download/android-v0.0.4/a.apk", "https://release-assets.githubusercontent.com/x?y=1")) assertTrue(u, Updates.trusted(u, false))
        for (u in listOf("http://github.com/13LA7E/Odys-Brows/releases/download/android-v0.0.4/a.apk", "https://github.com/someone/else/releases/download/android-v9/a.apk", "https://github.com/13LA7E/Odys-Brows/releases/download/v9/a.apk",
            "http://release-assets.githubusercontent.com/x", "https://githubusercontent.com.example.org/x", "https://evilgithubusercontent.com/x", "https://example.org/.githubusercontent.com", "https://x.githubusercontent.com@example.org/a")) assertFalse(u, Updates.trusted(u, false))
    }

    @Test fun whatTheAssistantMayRead() {
        for (u in listOf("http://localhost/", "https://192.168.1.1/", "https://printer/", "http://router.lan", "https://me@example.com/", "ftp://example.com", "http://2130706433/", "http://[::1]/", "https://a.example/ b")) assertFalse(u, Ai.safe(u))
    }

    @Test fun answersOfTheAssistant() {
        assertNull(Ai.shown("<think>hm")); assertNull(Ai.shown("<thi")); assertNull(Ai.shown("{\"tool\":")); assertEquals("Yes", Ai.shown("<think>hm</think>\nYes"))
        assertEquals("Hello world & you", Ai.plain("<head><title>x</title></head><p>Hello</p><script>bad()</script> world &amp; you"))
        val hit = Ai.hits("<a class=\"result__a\" href=\"//duckduckgo.com/l/?uddg=https%3A%2F%2Fa.example%2Fx&amp;rut=1\">A <b>name</b></a><a class=\"result__snippet\" href=\"#\">Some words</a>").single()
        assertEquals(Triple("A name", "https://a.example/x", "Some words"), hit)
    }
}
