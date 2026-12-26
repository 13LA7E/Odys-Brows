package browser.constellations

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.util.Random

class MergeTest {
    private fun un(s: String) = Regex("\\\\(u([0-9a-fA-F]{4})|n|t|\\\\)").replace(s) { m -> java.util.regex.Matcher.quoteReplacement(when (m.value[1]) { 'u' -> m.groupValues[2].toInt(16).toChar().toString(); 'n' -> "\n"; 't' -> "\t"; else -> "\\" }).let { if (it == "\\\\") "\\" else it } }

    /** The same lines the tests of `app/sync/src/marks.rs` read. */
    @Test fun theSameExamplesAsOnTheComputer() {
        val file = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, "app/sync/tests/marks.txt") }.first { it.exists() }
        var n = 0
        for (l in file.readLines().filter { it.isNotEmpty() && !it.startsWith("#") }) {
            val f = l.split('|')
            when (f[0]) {
                "clean" -> assertEquals(l, un(f[3]), Merge.clean(un(f[1]), f[2].toInt()))
                "id" -> assertEquals(l, f[2], Merge.hash(f[1]))
                "address" -> assertEquals(l, f[2] == "yes", Marks.entry(un(f[1]), "", "", 0) != null)
                "stamp" -> assertEquals(l, f[5], Marks.entry(f[1], un(f[2]), un(f[3]), f[4].toLong())!!.stamp())
                "wins" -> {
                    fun v(i: Int) = if (f[i + 1] == "gone") null else Marks.entry("https://example.com/", un(f[i + 1]), "", f[i + 2].toLong())
                    assertEquals(l, f[7] == "yes", Marks.wins(f[1].toLong(), v(1), f[4].toLong(), v(4)))
                }
                else -> throw AssertionError(l)
            }
            n++
        }
        assertTrue(n > 25)
    }

    private fun mark(n: Int, title: String) = Marks.entry("https://example.com/$n", title, "", n.toLong())!!
    /** As `Shared.lists` does it; the other side answers as the computer does. */
    private fun talk(a: Pair<String, Marks>, b: Pair<String, Marks>, cut: Int = 0) {
        var theirs: Merge.At? = null
        for (i in 1..60) {
            val m = Merge.ask(a.second, b.first, theirs)
            Merge.hear(b.second, a.first, m)
            val r = Merge.ask(b.second, a.first, m.have)
            if (i == cut) return // the answer never arrived
            val before = a.second.have(b.first) to theirs
            Merge.hear(a.second, b.first, r)
            theirs = r.have
            if (before == a.second.have(b.first) to theirs) return
        }
        throw AssertionError("they never come to an end")
    }

    @Test fun asksBeforeManyAreDeleted() {
        val all = (0 until 60).map { mark(it, "x") }
        for (delete in listOf(true, false)) {
            val a = Marks("a"); val b = Marks("b")
            a.local(all, 100); talk("a" to a, "b" to b); b.shown()
            assertEquals(60, b.live().size)
            a.local(all.take(30), 1000); talk("a" to a, "b" to b)
            assertEquals(60, b.live().size); assertEquals(30, b.asked!!.ids.size)
            b.decide(delete, 50); talk("a" to a, "b" to b)
            val left = if (delete) 30 else 60
            assertEquals(listOf(left, left), listOf(a.live().size, b.live().size)); assertNull(b.asked)
        }
    }

    @Test fun nothingIsSkippedOrReadTwice() {
        val m = Marks("me"); val e = listOf(Marks.Change(mark(1, "").id(), 9, mark(1, "")))
        assertEquals(false, Merge.hear(m, "x", Merge.Part("e", Merge.At("", 0), 50, 60, e))); assertTrue(m.live().isEmpty())
        assertEquals(true, Merge.hear(m, "x", Merge.Part("e", Merge.At("", 0), 0, 6, e)))
        assertEquals(false, Merge.hear(m, "x", Merge.Part("e", Merge.At("", 0), 0, 6, e)))
        assertEquals(Merge.At("e", 6), m.have("x"))
    }

    /** Two computers that never meet and this phone: clocks that differ, breaks in the connection, lists written late. */
    @Test fun threeDevicesEndWithTheSameList() {
        for (seed in 1L..60L) {
            val dice = Random(seed)
            val names = listOf("phone", "linux", "windows"); val skew = listOf(0L, 7_200_000L, -3_600_000L)
            val m = names.map { Marks("e$it") }; val list = MutableList(3) { emptyList<Marks.Entry>() }
            for (step in 0 until 200) {
                fun now(i: Int) = 1_800_000_000_000 + step * 1000 + skew[i]
                val i = dice.nextInt(3)
                when (dice.nextInt(6)) {
                    0, 1 -> { val u = "https://example.com/${dice.nextInt(25)}"; if (list[i].none { it.url == u }) list[i] = list[i] + Marks.entry(u, "new", "", now(i))!! }
                    2 -> if (list[i].isNotEmpty()) { val n = dice.nextInt(list[i].size); list[i] = list[i].mapIndexed { k, e -> if (k == n) e.copy(title = "t${dice.nextInt(9)}") else e } }
                    3 -> if (list[i].isNotEmpty()) { val n = dice.nextInt(list[i].size); list[i] = list[i].filterIndexed { k, _ -> k != n } }
                    else -> {
                        val c = 1 + dice.nextInt(2)
                        for (x in listOf(0, c)) m[x].local(list[x], now(x))
                        talk(names[0] to m[0], names[c] to m[c], dice.nextInt(4))
                        for (x in listOf(0, c)) { m[x].decide(true, now(x)); if (dice.nextInt(3) > 0) { m[x].local(list[x], now(x)); list[x] = m[x].live(); m[x].shown() } }
                    }
                }
            }
            repeat(4) { for (c in 1..2) {
                for (x in listOf(0, c)) m[x].local(list[x], 1_800_001_000_000 + skew[x])
                talk(names[0] to m[0], names[c] to m[c])
                for (x in listOf(0, c)) { m[x].decide(true, 0); list[x] = m[x].live(); m[x].shown() }
            } }
            assertEquals("seed $seed", list[0], list[1]); assertEquals("seed $seed", list[0], list[2])
        }
    }
}
