package browser.constellations

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.pow

class GlassTest {
    private fun part(c: Int, by: Int) = (c shr by and 255) / 255.0
    private fun light(c: Int) = listOf(16 to .2126, 8 to .7152, 0 to .0722).sumOf { (by, w) -> part(c, by).let { if (it <= .04045) it / 12.92 else ((it + .055) / 1.055).pow(2.4) } * w }
    private fun contrast(a: Int, b: Int): Double { val x = light(a); val y = light(b); return (maxOf(x, y) + .05) / (minOf(x, y) + .05) }
    private fun mix(a: Int, b: Int, s: Double) = listOf(16, 8, 0).fold(0) { c, by -> c or (((a shr by and 255) + ((b shr by and 255) - (a shr by and 255)) * s).toInt() shl by) }
    private val text = 0xE8ECEF; private val muted = 0x7D868F; private val surface = 0x13161A; private val accent = 0x5AD0F0

    @Test fun wordsAreReadableOverAnyPage() {
        for (full in listOf(false, true)) for (page in listOf(0xFFFFFF, 0xFFD34D, 0x48C6FF, 0x00FF00, 0xFF0000, 0)) {
            val a = IntArray(40) { page }
            frost(a, 8, 5, full, mix(surface, accent, if (full) .07 else .04))
            // The light that falls in from above lies over it.
            val ground = mix(a[0], mix(0xFFFFFF, accent, .45), if (full) .08 else .05)
            assertTrue("$full ${page.toString(16)} text", contrast(text, ground) >= 7)
            val quiet = contrast(mix(muted, text, if (full) .54 else .44), ground)
            assertTrue("$full ${page.toString(16)} quiet $quiet", quiet >= 4.5)
        }
    }

    @Test fun aHardEdgeBecomesSoft() {
        val a = IntArray(40 * 10) { if (it % 40 < 20) 0xFFFFFF else 0 }
        frost(a, 40, 10, true, surface)
        val row = (0 until 40).map { a[5 * 40 + it] and 255 }
        assertEquals(row, row.sortedDescending())
        assertTrue(row.zipWithNext().maxOf { (x, y) -> x - y } < (row.first() - row.last()) / 3)
    }
}
