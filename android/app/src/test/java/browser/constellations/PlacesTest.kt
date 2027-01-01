package browser.constellations

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PlacesTest {
    @Test fun everyStarHasAPlaceOfItsOwn() {
        assertEquals(listOf(0, 1, 2), Places.settle(listOf(-1, -1, -1))) // pinned with a version that had no places
        assertEquals(listOf(4, 0, 9), Places.settle(listOf(4, 4, 9)))
        assertEquals(listOf(1, 0, 2), Places.settle(listOf(-1, 0, 9999)))
        assertEquals(20, Places.settle(List(20) { it % 3 }).toSet().size)
    }

    @Test fun aPlaceIsAlwaysOffByTheSame() {
        for (p in 0 until 600) assertTrue(Places.swing(p) in -1f..1f && Places.swing(p) == Places.swing(p))
    }

    @Test fun newsAreCountedInTheTitle() {
        assertEquals(listOf(0, 3, 12, 99, 0), listOf("Inbox", "Inbox (3) - Mail", "(12) Chat", "(99+) Chat", "Film (part two)").map(Places::news))
    }
}
