package browser.constellations

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.io.RandomAccessFile

/** Needs ffmpeg, which makes the pieces and reads the joined film back. */
class FragmentsTest {
    private val room = File(System.getProperty("java.io.tmpdir"), "fragments-${System.nanoTime()}").apply { mkdirs() }
    private fun run(vararg c: String): String { val p = ProcessBuilder(*c).directory(room).redirectErrorStream(true).start(); val t = p.inputStream.bufferedReader().readText(); assertEquals(t.takeLast(600), 0, p.waitFor()); return t }
    private fun can() = runCatching { ProcessBuilder("ffmpeg", "-version").start().waitFor() == 0 }.getOrDefault(false)
    /** The pieces of a list one after the other, each head before the first that needs it, as the download writes them. */
    private fun whole(name: String): File {
        var head: Stream.Piece? = null
        return File(room, "$name.all").apply { outputStream().use { o -> for (p in Stream.reel(File(room, "$name.m3u8").readText(), "https://v.example/").pieces) {
            if (p.head !== head) { head = p.head; o.write(File(room, head!!.url.substringAfterLast('/')).readBytes()) }; o.write(File(room, p.url.substringAfterLast('/')).readBytes()) } } }
    }
    private fun make(name: String, seconds: Int, vararg how: String) = run("ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=25:d=$seconds", "-f", "lavfi", "-i", "sine=440:r=44100:d=$seconds", *how,
        "-hls_segment_type", "fmp4", "-hls_time", "2", "-hls_list_size", "0", "-hls_fmp4_init_filename", "$name-head.mp4", "-hls_segment_filename", "$name-%d.m4s", "$name.m3u8")
    private fun join(vararg f: File): File { val out = File(room, "out.mp4"); out.delete(); RandomAccessFile(out, "rw").use { Fragments.join(f.toList(), it.channel) { true } }; return out }
    /** Every picture or piece of sound as it is decoded, with the time it is shown at. */
    private fun seen(f: String, kind: String) = run("ffmpeg", "-v", "error", "-i", f, "-map", "0:$kind", "-fps_mode", "passthrough", "-f", "framemd5", "-").lines().filter { it.isNotEmpty() && it[0] != '#' }.map { l -> l.split(',').map(String::trim).let { it[2] to it[5] } }
    private val vp9 = arrayOf("-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-g", "50")

    @Test fun aPictureAndASoundFromTwoListsBecomeOneFilm() {
        assumeTrue(can())
        make("v", 7, "-map", "0:v", *vp9); make("a", 7, "-map", "1:a", "-c:a", "aac")
        val out = join(whole("v"), whole("a"))
        assertEquals(175, seen("out.mp4", "v").size)
        assertEquals(seen("v.m3u8", "v"), seen("out.mp4", "v")); assertEquals(seen("a.m3u8", "a").map { it.second }, seen("out.mp4", "a").map { it.second })
        val says = run("ffprobe", "-v", "error", "-show_entries", "stream=codec_name,start_time:format=duration", "-of", "csv", out.name)
        assertTrue(says, "vp9" in says && "aac" in says)
        assertEquals(7.0, says.lines().first { it.startsWith("format") }.substringAfter(',').toDouble(), .1)
        // Going to a place in the middle works from the tables alone.
        assertEquals(seen("v.m3u8", "v")[100].second, run("ffmpeg", "-v", "error", "-ss", "4", "-i", "out.mp4", "-map", "0:v", "-frames:v", "1", "-f", "framemd5", "-").lines().last { it.isNotEmpty() && it[0] != '#' }.substringAfterLast(',').trim())
    }

    @Test fun picturesOutOfOrderAndBothInOneFile() {
        assumeTrue(can())
        make("m", 6, "-c:v", "libx264", "-preset", "veryfast", "-bf", "2", "-g", "50", "-c:a", "ac3")
        join(whole("m"))
        assertEquals(seen("m.m3u8", "v").map { it.second }, seen("out.mp4", "v").map { it.second }); assertEquals(150, seen("out.mp4", "v").size)
        assertEquals(seen("m.m3u8", "a").map { it.second }, seen("out.mp4", "a").map { it.second })
    }

    @Test fun anInsertionWhoseClockBeginsAgain() = insertion(0)
    @Test fun anInsertionWithAnotherHeadAndAnotherClock() = insertion(500)
    private fun insertion(clock: Int) {
        assumeTrue(can())
        make("one", 4, "-map", "0:v", *vp9); make("two", 4, "-map", "0:v", "-vf", "scale=160:90,hue=h=90", "-g", "50", *vp9)
        val rest = { n: String -> File(room, "$n.m3u8").readLines().filter { it.startsWith("#EXT-X-MAP") || it.startsWith("#EXTINF") || !it.startsWith("#") && it.isNotEmpty() } }
        File(room, "both.m3u8").writeText((listOf("#EXTM3U") + rest("one") + "#EXT-X-DISCONTINUITY" + rest("two") + "#EXT-X-ENDLIST").joinToString("\n"))
        val all = whole("both")
        if (clock > 0) all.writeBytes(all.readBytes().also { b -> val two = String(b, Charsets.ISO_8859_1).let { s -> s.lastIndexOf("moov").let { from -> Regex("tfdt").findAll(s, from).map { it.range.first }.toList() } }
            for (i in two) java.nio.ByteBuffer.wrap(b).let { w -> w.putLong(i + 8, w.getLong(i + 8) + clock * 12800L) } })
        join(all)
        val times = run("ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "packet=pts_time", "-of", "csv=p=0", "out.mp4").lines().filter { it.isNotBlank() }.map { it.trim(',').toDouble() }
        assertEquals(200, times.size); assertEquals(7.96, times.last() - times.first(), .05)
        assertTrue(times.zipWithNext().all { (a, b) -> b - a in .03.. .05 })
    }

    @Test fun whatIsDamagedOrProtectedIsSaid() {
        assumeTrue(can())
        make("v", 4, "-map", "0:v", *vp9); val f = whole("v"); val b = f.readBytes()
        for (n in listOf(b.size - 500, b.size / 2, 900)) { f.writeBytes(b.copyOf(n)); assertThrows(Stream.No::class.java) { join(f) } }
        f.writeBytes(b.copyOf().also { x -> val i = String(x, 0, 3000, Charsets.ISO_8859_1).indexOf("vp09", 200); "encv".toByteArray().copyInto(x, i) })
        assertThrows(Stream.No::class.java) { join(f) }
        f.writeBytes(b); assertThrows(java.io.InterruptedIOException::class.java) { RandomAccessFile(File(room, "x"), "rw").use { Fragments.join(listOf(f), it.channel) { false } } }
    }

    @org.junit.After fun away() { System.getenv("KEEP")?.let { room.copyRecursively(File(it, room.name), true) }; room.deleteRecursively() }
}
