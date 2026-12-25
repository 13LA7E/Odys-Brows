package browser.constellations

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AddressTest {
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

    @Test fun files() {
        val pdf = { _: String -> "pdf" }
        fun n(d: String?, u: String = "https://a.com/") = Address.fileName(d, u, "application/pdf", pdf)
        assertEquals("a b.pdf", n("attachment; filename=\"a b.pdf\""))
        assertEquals("ü.pdf", n("attachment; filename=x.pdf; filename*=UTF-8''%C3%BC.pdf"))
        assertEquals("passwd.pdf", n("attachment; filename=\"../../etc/passwd\""))
        assertEquals("x.txt", n("attachment; filename=\"..\\..\\x.txt\""))
        assertEquals("bashrc.pdf", n("attachment; filename=.bashrc"))
        assertEquals("evilfdp.apk", n("attachment; filename=\"evil\u202Efdp.apk\""))
        assertEquals("c d.zip", n(null, "https://a.com/b/c%20d.zip?x=/y"))
        assertEquals("download.pdf", n(null))
        assertEquals(120, n("attachment; filename=" + "x".repeat(300) + ".pdf").length)
    }
}
