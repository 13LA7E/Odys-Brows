package browser.constellations

import org.junit.Assert.*
import org.junit.Test
import java.io.File

class LinkTest {
    private val id = "A".repeat(43); private val secret = "b".repeat(22)

    @Test fun readsTheCode() {
        val c = Link.read("CNST1|$id|$secret|47815|192.168.1.20,100.70.0.2")!!
        assertEquals(listOf("192.168.1.20", "100.70.0.2"), c.at); assertEquals(47815, c.port); assertEquals(id, c.id)
    }
    @Test fun refusesOtherCodes() {
        for (t in listOf("", "https://example.com", "CNST2|$id|$secret|47815|192.168.1.20", "CNST1|$id|short|47815|192.168.1.20", "CNST1|$id|$secret|0|192.168.1.20",
            "CNST1|$id|$secret|70000|192.168.1.20", "CNST1|$id|$secret|47815|", "CNST1|$id|$secret|47815|8.8.8.8", "CNST1|$id|$secret|47815|192.168.1.20|x", "CNST1|$id|$secret|47815|192.168.1.20\n")) assertNull(t, Link.read(t))
    }
    @Test fun onlyNearAddresses() {
        for (a in listOf("10.0.0.1", "192.168.0.1", "172.16.0.1", "172.31.9.9", "100.64.0.1", "100.127.1.1")) assertTrue(a, Link.near(a))
        for (a in listOf("8.8.8.8", "127.0.0.1", "172.32.0.1", "100.128.0.1", "192.169.0.1", "10.0.0", "10.0.0.256", "010.0.0.1", "10.0.0.1.1", "a.b.c.d", "")) assertFalse(a, Link.near(a))
    }
    /** The same bytes the computer's half is tested with. */
    @Test fun asksAsTheComputerExpects() {
        val at = File("../../app/sync/tests")
        val (ask, answer) = Link.question(java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(ByteArray(32) { 7 }), 1_800_000_000, ByteArray(16) { 9 })
        fun b64(b: ByteArray) = java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(b)
        assertEquals(File(at, "ask.txt").readText().trim(), b64(ask)); assertEquals(File(at, "answer.txt").readText().trim(), b64(answer))
    }
    /** Run by `android/test/find.sh`, between two networks of its own. */
    @Test fun findsTheComputer() {
        val at = System.getenv("SYNC_AT"); org.junit.Assume.assumeTrue(at != null)
        fun computer(key: String) = Link.Computer(id, "Desk", 47815, listOf("192.168.250.250"), key, 0)
        assertEquals(at, Link.find(computer(System.getenv("SYNC_FIND")!!)))
        assertNull("another key", Link.find(computer("C".repeat(43))))
    }
}
