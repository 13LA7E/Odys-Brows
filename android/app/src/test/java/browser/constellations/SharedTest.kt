package browser.constellations

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class SharedTest {
    @Test fun onlyAddressesOnTheWeb() {
        assertNotNull(Shared.page("A page", "https://example.com/a?b#c"))
        assertNotNull(Shared.page("", "http://192.168.0.2:8080/"))
        for (bad in listOf("", "about:blank", "file:///sdcard/a", "javascript:alert(1)", "intent://x#Intent;end", "https://", "https://name:secret@example.com/", "https://a\\b/", "https://exa mple.com/", "https://example.com/\n", "https://example.com/" + "a".repeat(8192)))
            assertNull(bad.take(40), Shared.page("x", bad))
    }

    @Test fun titlesAreOnePlainLine() {
        assertEquals("a b", Shared.page("a\nb", "https://example.com/")!!.title)
        assertEquals("gpj.exe", Shared.page("\u202egpj.exe\u200b", "https://example.com/")!!.title)
        assertEquals(200, Shared.page("a".repeat(900), "https://example.com/")!!.title.length)
    }
}
