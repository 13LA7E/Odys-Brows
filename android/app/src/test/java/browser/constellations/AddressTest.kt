package browser.constellations

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AddressTest {
    @Test fun aSearchOutlivesItsConversation() {
        val was = "https://search.brave.com/ask?q=how+far&conversation=09fd&source=web"
        assertEquals("https://search.brave.com/ask?q=how+far&source=web", Address.searchAgain(was, "https://search.brave.com/ask"))
        assertEquals("https://search.brave.com/ask?q=how+far&source=web", Address.searchAgain(was, "https://search.brave.com/"))
        for ((a, b) in listOf(was to "https://search.brave.com/search?q=else", was to "https://example.com/", "https://search.brave.com/ask?q=x" to "https://search.brave.com/", "https://search.brave.com/ask?conversation=1" to "https://search.brave.com/", "https://example.com/?q=x&conversation=1" to "https://example.com/"))
            assertEquals(null, Address.searchAgain(a, b))
    }

    @Test fun typed() {
        assertEquals("https://example.com", Address.of(" example.com "))
        assertEquals("https://sub.example.co.uk/a?b=c d".replace(" ", ""), Address.of("sub.example.co.uk/a?b=cd"))
        assertEquals("http://example.com/x", Address.of("http://example.com/x"))
        assertEquals("http://192.168.1.10:8080/x", Address.of("192.168.1.10:8080/x"))
        assertEquals("http://localhost:3000", Address.of("localhost:3000"))
        assertEquals("https://münchen.de", Address.of("münchen.de"))
        for (s in listOf("", "stars", "how tall is 5.11", "3.14", "1.5+2.5", "me@example.com", "javascript:alert(1)", "file:///sdcard/x", "content://x/y", "intent://x#Intent;end", "data:text/html,x", "about:config", "999.1.1.1", "example.com:abc", "a..b", ".com", "https://", "what.is this"))
            assertNull(s, Address.of(s))
    }

    @Test fun shown() {
        assertEquals("example.com", Address.host("https://good.com@example.com:443/x"))
        assertEquals("example.com", Address.host("https://example.com\\@good.com/"))
        assertEquals("example.com", Address.site("https://www.example.com/"))
        assertEquals("[::1]", Address.host("http://[::1]:80/"))
        assertEquals("", Address.host("data:text/html,https://good.com"))
        assertEquals("", Address.path("https://a.com/"))
        assertEquals("/b?c", Address.path("https://a.com/b?c"))
    }

    @Test fun names() {
        for ((url, name) in listOf("https://www.youtube.com/watch?v=1" to "YouTube", "https://m.youtube.com/" to "YouTube", "https://search.brave.com/" to "Brave", "https://www.example.com" to "Example", "https://news.example.co.uk/a" to "Example", "https://en.wikipedia.org/wiki/Star" to "Wikipedia",
            // Nothing that could pass for another site.
            "https://youtube.xyz" to "youtube.xyz", "https://youtube.com.example.net" to "Example", "https://paypal-login.com" to "paypal-login.com", "https://secure-paypal.example" to "secure-paypal.example", "https://google.github.io" to "google.github.io", "https://sites.google.com/x" to "sites.google.com",
            "https://xn--pypal-4ve.com" to "xn--pypal-4ve.com", "http://youtube.com" to "youtube.com", "https://192.168.1.1" to "192.168.1.1", "https://localhost" to "localhost", "https://[::1]/" to "[::1]", "https://youtube.com@evil.com/" to "Evil", "data:text/html,youtube.com" to ""))
            assertEquals(url, name, Address.name(url))
    }

    @Test fun files() {
        val pdf = { _: String -> "pdf" }
        fun n(d: String?, u: String = "https://a.com/") = Address.fileName(d, u, "application/pdf", pdf)
        assertEquals("a b.pdf", n("attachment; filename=\"a b.pdf\""))
        // The program that hands a file out is not the file.
        val ends = mapOf("video/mp4" to "mp4", "video/webm" to "webm", "text/html" to "html", "application/octet-stream" to "bin", "application/pdf" to "pdf", "audio/mpeg" to "mp3")
        fun of(u: String, t: String?, d: String? = null) = Address.fileName(d, u, t, ends::get)
        assertEquals("get_file.mp4", of("https://a.com/get_file.php?id=5", "video/mp4"))
        assertEquals("clip.mp4", of("https://a.com/x", "video/mp4", "attachment; filename=clip.php"))
        assertEquals("get.webm", of("https://a.com/get.aspx", "video/webm"))
        assertEquals("doc.pdf", of("https://a.com/doc.php", "application/pdf"))
        assertEquals("index.php", of("https://a.com/index.php", "text/html"))
        assertEquals("get.php", of("https://a.com/get.php", "application/octet-stream"))
        assertEquals("trip.v2.mp4", of("https://a.com/trip.v2", "video/mp4"))
        assertEquals("trip.mkv", of("https://a.com/trip.mkv", "video/mp4"))
        assertEquals("a.bin", of("https://a.com/a", "application/octet-stream"))
        assertEquals("ü.pdf", n("attachment; filename=x.pdf; filename*=UTF-8''%C3%BC.pdf"))
        assertEquals("passwd.pdf", n("attachment; filename=\"../../etc/passwd\""))
        assertEquals("x.txt", n("attachment; filename=\"..\\..\\x.txt\""))
        assertEquals("bashrc.pdf", n("attachment; filename=.bashrc"))
        assertEquals("evilfdp.apk", n("attachment; filename=\"evil\u202Efdp.apk\""))
        assertEquals("c d.zip", n(null, "https://a.com/b/c%20d.zip?x=/y"))
        assertEquals("download.pdf", n(null))
        assertEquals(120, n("attachment; filename=" + "x".repeat(300) + ".pdf").length)
    }

    @Test fun whatLiesInTheOwnNetworkIsTold() {
        for (u in listOf("http://localhost/", "http://127.0.0.1:80/", "http://192.168.1.1/a", "http://10.1.2.3", "http://172.20.0.1", "http://169.254.169.254/", "http://100.64.0.1", "http://printer.local./", "http://[::1]/", "http://[fe80::1]/", "http://[fd00::1]:8/",
            "http://[::ffff:10.0.0.1]/", "http://2130706433/", "http://0x7f.1/", "http://127.1/", "http://nas.lan/", "http://[0:0:0:0:0:0:0:1]/", "http://[0:0:0:0:0:ffff:c0a8:101]/", "http://012.1.2.3/", "http://127%2e0%2e0%2e1/", "http://127\u30020\u30020\u30021/", "http://\uFF11\uFF12\uFF17.0.0.1/")) assertTrue(u, Address.atHome(u))
        for (u in listOf("https://example.com/", "http://8.8.8.8/", "http://172.32.0.1/", "http://100.128.0.1/", "http://[2001:db8::1]/", "https://10.example.com/", "https://localhost.example.com/")) assertFalse(u, Address.atHome(u))
    }

    @Test fun aServerIsSchemeNameAndPort() {
        assertEquals(Address.origin("https://a.example/x"), Address.origin("https://A.example:443/y?z"))
        for (u in listOf("http://a.example/x", "https://a.example:8443/", "https://b.example/", "nonsense")) assertTrue(u, Address.origin(u) != Address.origin("https://a.example/"))
    }
}
