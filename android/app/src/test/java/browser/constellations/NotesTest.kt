package browser.constellations

import org.junit.Assert.*
import org.junit.Test

class NotesTest {
    @Test fun aNotesNameIsItsFirstWords() {
        for ((text, name) in listOf("# Shopping\n- [ ] milk" to "Shopping", "\n\n- [x] **milk**\neggs" to "milk", "![a cat](note:00000000000000aa.jpg)\n" to "Picture", "![](note:00000000000000aa.jpg)\nA cat" to "A cat",
            "" to "Note", "> [Words](https://a.example/b) here" to "Words here", "12. twelve" to "twelve", "```kt\nval x = 1" to "val x = 1")) assertEquals(text, name, Notes.title(text))
        assertEquals("milk eggs", Notes.rest("# Shopping\n\n- [ ] milk\n- eggs"))
    }
    @Test fun aPageAndWordsOfItCarryTheirLink() {
        assertEquals("# A  page".replace("  ", " ") + "\n\n[a.example](https://a.example/x_%281%29)\n", Notes.fromPage("", " A\n page ", "https://a.example/x_(1)"))
        assertEquals("> one\n> two\n\n[A page](https://a.example/)\n", Notes.fromPage(" one\n two ", "A [page]", "https://a.example/"))
        assertEquals("# a.example\n\n[a.example](https://a.example/)\n", Notes.fromPage("", "", "https://a.example/"))
    }
    @Test fun namesNeverLeaveTheFolder() {
        assertEquals("a b", Notes.fileName("../a/\u0000b..").trim()); assertEquals("Note", Notes.fileName("..."))
        for (bad in listOf("../x.png", "00000000000000aa.exe", "00000000000000AA.png", "/etc/passwd")) assertFalse(Notes.PICTURE.matches(bad))
        assertEquals(listOf("00000000000000aa.png"), Notes.pictures("![](note:00000000000000aa.png) ![](note:../../x.png)"))
    }
    @Test fun aNewLineGoesOnWithTheList() {
        for ((line, next) in listOf("- milk" to "- ", "  - [x] milk" to "  - [ ] ", "9. nine" to "10. ", "> so" to "> ", "# Head" to "", "words" to "", "3) c" to "4) ")) assertEquals(line, next, Pen.goesOn(line))
        for (empty in listOf("- ", "- [ ] ", "1. ", "> ")) assertNull(empty, Pen.goesOn(empty))
    }
}
