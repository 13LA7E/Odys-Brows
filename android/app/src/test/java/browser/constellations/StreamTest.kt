package browser.constellations

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class StreamTest {
    @Test fun aSizeAVideoDoesNotHaveBecomesTheNextSmaller() {
        val there = listOf("hd720", "large", "small")
        assertEquals("hd720", PagePlay.fitting(there, "hd1080"))
        assertEquals("large", PagePlay.fitting(there, "large"))
        assertEquals("small", PagePlay.fitting(there, "medium"))
        assertEquals("small", PagePlay.fitting(there, "tiny"))
        assertEquals("", PagePlay.fitting(emptyList(), "hd1080"))
    }

    @Test fun aPictureBeforeAPieceIsLeftOut() {
        val stream = ByteArray(188 * 7) { if (it % 188 == 0) 0x47 else 1 }
        assertEquals(0, Stream.begins(stream))
        assertEquals(70, Stream.begins(ByteArray(70).also { it[0] = 0x89.toByte(); it[1] = 0x47 } + stream))
        assertEquals(0, Stream.begins(byteArrayOf(0, 0, 0, 24) + "styp".toByteArray() + stream)); assertEquals(0, Stream.begins(ByteArray(40)))
    }

    @Test fun soundFramesAreCutOutOfAStream() {
        fun frame(vararg body: Int) = (7 + body.size).let { n -> intArrayOf(0xFF, 0xF1, 0x50, 0x80 or (n shr 11), n shr 3 and 0xFF, (n and 7 shl 5) or 0x1F, 0xFC, *body) }
        fun of(vararg parts: IntArray) = java.nio.ByteBuffer.wrap(parts.flatMap { it.toList() }.map(Int::toByte).toByteArray())
        val two = of(frame(1, 2, 3), frame(4, 5))
        assertEquals(listOf(7..9, 17..18), Stream.adts(two, two.capacity()))
        // The rest of a frame that was cut off is left out; sound that has no headers is taken as it is.
        assertEquals(listOf(7..9), Stream.adts(two, two.capacity() - 1))
        assertEquals(null, Stream.adts(of(intArrayOf(0x21, 0x10, 5, 6, 7, 8, 9, 10)), 8))
        assertEquals(null, Stream.adts(of(intArrayOf(0xFF)), 1))
    }

    private val base = "https://v.example/a/master.m3u8?t=1"

    @Test fun sizes() {
        val l = Stream.choices("""#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="s",NAME="de",DEFAULT=NO,URI="de.m3u8"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="s",NAME="en",DEFAULT=YES,URI="en.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,CODECS="avc1.4d,mp4a.40"
low/list.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,AUDIO="s"
/top/list.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360
https://b.example/better.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=720x1280
stands.m3u8
""", base)
        assertEquals(listOf("1080p", "720p", "360p"), l.map { it.name })
        assertEquals("https://v.example/top/list.m3u8", l[0].url)
        assertEquals("https://v.example/a/en.m3u8", l[0].sound)
        assertEquals("https://b.example/better.m3u8", l[2].url)
        assertEquals("", l[2].sound)
        assertTrue(Stream.choices("#EXTM3U\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST", base).isEmpty())
    }

    @Test fun pieces() {
        val r = Stream.reel("""#EXTM3U
#EXT-X-MEDIA-SEQUENCE:7
#EXT-X-MAP:URI="init.mp4",BYTERANGE="600@10"
#EXTINF:4.5,
#EXT-X-BYTERANGE:100@200
all.mp4
#EXTINF:4,
#EXT-X-BYTERANGE:50
all.mp4
#EXT-X-KEY:METHOD=AES-128,URI="k.bin",IV=0x0102
#EXTINF:3,title, with a comma
b.ts
#EXT-X-KEY:METHOD=NONE
#EXTINF:3,
c.ts
#EXT-X-ENDLIST""", base)
        assertEquals(10L, r.pieces[0].head!!.from); assertEquals(600L, r.pieces[0].head!!.size)
        assertEquals(listOf(200L to 100L, 300L to 50L, 0L to -1L, 0L to -1L), r.pieces.map { it.from to it.size })
        assertEquals(listOf(7L, 8L, 9L, 10L), r.pieces.map { it.number })
        assertEquals("https://v.example/a/k.bin", r.pieces[2].key!!.url)
        assertEquals(16, r.pieces[2].key!!.iv!!.size); assertEquals(2, r.pieces[2].key!!.iv!![15].toInt())
        assertNull(r.pieces[3].key)
        assertEquals(14.5, r.seconds, .001)
    }

    @Test fun refused() {
        fun no(t: String) = assertThrows(Stream.No::class.java) { Stream.reel(t, base) }.message!!
        assertTrue("live" in no("#EXTM3U\n#EXTINF:4,\na.ts"))
        assertTrue("copy-protected" in no("#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\"\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST"))
        assertTrue("copy-protected" in no("#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,KEYFORMAT=\"com.apple.streamingkeydelivery\",URI=\"k\"\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST"))
        no("<html>"); no("#EXTM3U\n#EXTINF:4,\nfile:///etc/passwd\n#EXT-X-ENDLIST")
    }

    @Test fun opened() {
        val key = ByteArray(16) { it.toByte() }; val iv = java.nio.ByteBuffer.allocate(16).putLong(0).putLong(9).array()
        val shut = javax.crypto.Cipher.getInstance("AES/CBC/PKCS5Padding").run { init(1, javax.crypto.spec.SecretKeySpec(key, "AES"), javax.crypto.spec.IvParameterSpec(iv)); doFinal("stars".toByteArray()) }
        assertArrayEquals("stars".toByteArray(), Stream.open(shut, key, Stream.Piece("", 0, -1, Stream.Key("", null), 9, 1.0)))
    }

    /** Of several streams on a page, the one that is as long as the film. */
    @Test fun fitting() {
        val all = listOf("ad" to 15.0, "film" to 1204.5, "clip" to 95.0, "unknown" to 0.0)
        assertEquals("film", Stream.fitting(all, 1200.0))
        assertEquals("ad", Stream.fitting(all, 14.0))
        assertEquals("ad", Stream.fitting(all, 0.0)) // nobody knows how long it is: the first, as before
        assertEquals("ad", Stream.fitting(all, 5000.0))
        assertNull(Stream.fitting(emptyList<Pair<String, Double>>(), 10.0))
    }

    @Test fun realNames() {
        fun b(vararg x: Any) = x.fold(ByteArray(0)) { a, v -> a + if (v is String) v.toByteArray(Charsets.ISO_8859_1) else byteArrayOf((v as Int).toByte()) }
        val film = b(0, 0, 0, 0x20, "ftypisom", 0, 0, 2, 0)
        assertEquals("get_file.mp4", Files.better("get_file.php", film))
        assertEquals("file.mp4", Files.better("file.bin", film))
        assertEquals("video.mp4", Files.better("video", film))
        assertEquals("film.webm", Files.better("film.mp4", b(0x1A, 0x45, 0xDF, 0xA3, "....webm")))
        assertNull(Files.better("film.mp4", film)); assertNull(Files.better("notes.txt", film))
        assertNull(Files.better("page.php", b("<!DOCTYPE html><html>")))
        assertEquals("webm", Files.real(b(0x1A, 0x45, 0xDF, 0xA3, "....webm")))
        assertEquals("m4a", Files.real(b(0, 0, 0, 0x20, "ftypM4A ")))
        assertEquals("html", Files.real(b("\n <html>")))
        assertEquals("", Files.real(b("")))
    }

    @Test fun aListFromTheWebCantAskTheOwnNetwork() {
        fun list(piece: String) = "#EXTM3U\n#EXTINF:4,\n$piece\n#EXT-X-ENDLIST"
        assertThrows(Stream.No::class.java) { Stream.reel(list("http://192.168.1.1/reboot"), "https://example.com/a.m3u8") }
        assertThrows(Stream.No::class.java) { Stream.reel(list("//127.0.0.1/x"), "https://example.com/a.m3u8") }
        assertEquals(1, Stream.reel(list("b.ts"), "http://192.168.1.20/a.m3u8").pieces.size)
    }
}
