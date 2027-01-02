package browser.constellations

import org.json.JSONArray
import org.json.JSONObject
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec

/** The desktop's backup file (`app/shell/src/backup.rs`): AES-256-GCM, with the key made from the password by PBKDF2. Either program opens the other's. */
object Backup {
    private val MAGIC = "CNSTBKP1".toByteArray()
    private const val ROUNDS = 600_000
    private const val HEAD = 8 + 4 + 16 + 12
    const val LARGEST = 32 * 1024 * 1024
    const val SHORTEST = 10

    private fun cipher(mode: Int, head: ByteArray, rounds: Int, password: String): Cipher {
        val key = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(PBEKeySpec(password.toCharArray(), head.copyOfRange(12, 28), rounds, 256)).encoded
        return Cipher.getInstance("AES/GCM/NoPadding").apply { init(mode, SecretKeySpec(key, "AES"), GCMParameterSpec(128, head.copyOfRange(28, 40))); updateAAD(head) }
    }
    fun lock(text: String, password: String, rounds: Int = ROUNDS): ByteArray {
        val head = ByteBuffer.allocate(HEAD).order(ByteOrder.LITTLE_ENDIAN).put(MAGIC).putInt(rounds).put(ByteArray(28).also { SecureRandom().nextBytes(it) }).array()
        return (head + cipher(Cipher.ENCRYPT_MODE, head, rounds, password).doFinal(text.toByteArray())).also { check(it.size <= LARGEST) } // it could not be opened again
    }
    /** Null when the password is wrong or the file is damaged. Throws when it is no such file. */
    fun open(file: ByteArray, password: String): String? {
        require(file.size > HEAD && file.size <= LARGEST && file.copyOf(8).contentEquals(MAGIC))
        val rounds = ByteBuffer.wrap(file, 8, 4).order(ByteOrder.LITTLE_ENDIAN).int
        require(rounds in 1..10_000_000) // a made-up file must not keep the phone busy for hours
        return runCatching { String(cipher(Cipher.DECRYPT_MODE, file.copyOf(HEAD), rounds, password).doFinal(file, HEAD, file.size - HEAD)) }.getOrNull()
    }
}

fun MainActivity.backupPage() = sheets.open("Backup") {
    words("One file with your settings, bookmarks, notes and, if you like, passwords, for another phone. Constellations on a computer opens it too and takes all but the settings. Conversations are not in it.")
    var with = false
    switch("With the passwords", "Needs your fingerprint or screen lock.", false) { with = it }
    button("Save a backup", true) {
        val a = cards.field("Password for the file", secret = true); val b = cards.field("Once more", secret = true)
        cards.question("Lock the backup", "At least ${Backup.SHORTEST} characters. Without this password nobody can open the file, you neither.", listOf(a, b), listOf("Cancel" to {}, "Save" to {
            val p = a.text.toString()
            if (p.length < Backup.SHORTEST) say("The password is too short") else if (p != b.text.toString()) say("These are two different passwords")
            else if (with) vault.unlock(this@backupPage, "Put the passwords into the backup") { if (it) write(p, true) } else write(p, false)
        }))
    }
    button("Restore a backup…") { pickFiles(arrayOf("*/*"), false) { f -> f.firstOrNull()?.let { uri ->
        val bytes = runCatching { contentResolver.openInputStream(uri)?.use { it.readNBytesUpTo(Backup.LARGEST + 1) } }.getOrNull()
        if (bytes == null) say("That file can’t be read") else restore(bytes)
    } } }
    words("Restoring replaces the settings and adds bookmarks, notes and passwords that are not here yet.", 13f)
}

private fun MainActivity.write(password: String, passwords: Boolean) {
    say("Locking the backup")
    val phone = JSONObject(Prefs.all().mapValues { (_, v) -> if (v is Set<*>) JSONArray(v.toList()) else v })
    val marks = JSONArray(tabs.book.marks().map { JSONObject().put("url", it.url).put("title", it.title).put("folder", it.folder) })
    val notes = Notes.of(this)
    notes.load { val some = notes.all.values.filter { it.trashed == 0L }.map { Note(it.id, it.text, it.folder, it.pinned, it.made, it.changed) }; var left = 0
    Net.aside({ Backup.lock(JSONObject().put("phone", phone).put("bookmarks", marks).apply { if (passwords) put("passwords", vault.file()); left = notes.pack(some, this, Backup.LARGEST / 2) }.toString(), password) }) { r ->
        val file = r.getOrNull() ?: return@aside say("The backup could not be made")
        saveAs("constellations.backup", "application/octet-stream") { it.write(file) }
        if (left > 0) cards.question("Not every picture fits", "$left of the pictures in your notes are not in the backup. The notes are. “Export all notes” in Notes saves every picture.", buttons = listOf("OK" to {}))
    } }
}

private fun MainActivity.restore(file: ByteArray) {
    val a = cards.field("Password of the file", secret = true)
    cards.question("Open the backup", "", listOf(a), listOf("Cancel" to {}, "Open" to {
        say("Opening the backup")
        Net.aside({ Backup.open(file, a.text.toString())?.let(::JSONObject) }) { r ->
            if (r.isFailure) return@aside say("That is no Constellations backup")
            val o = r.getOrNull() ?: return@aside cards.question("It does not open", "The password is wrong, or the file is damaged.", buttons = listOf("Cancel" to {}, "Try again" to { restore(file) }))
            val book = tabs.book
            val have = book.marks().map { it.url }.toHashSet()
            var marks = 0
            o.optJSONArray("bookmarks")?.let { l -> for (i in l.length() - 1 downTo 0) l.optJSONObject(i)?.let { m -> if (Address.isWeb(m.optString("url")) && have.add(m.optString("url"))) { book.mark(m.optString("url"), m.optString("title"), m.optString("folder")); marks++ } } }
            val notes = Notes.of(this); notes.load { val written = notes.unpack(o)
            // Settings of a computer have other meanings here; only those of a phone are taken.
            o.optJSONObject("phone")?.let { Prefs.put(it); Engine.apply(); Engine.tell(); restyle(); again() }
            val csv = if (o.isNull("passwords")) "" else o.optString("passwords")
            fun told(n: Int) = say("Restored: " + listOf(marks to "bookmark", written to "note", n to "password").filter { it.first > 0 || it.second == "bookmark" }.joinToString { (k, w) -> "$k $w" + if (k == 1) "" else "s" })
            if (csv.isEmpty()) told(0) else if (!vault.possible(this)) say("The passwords need a screen lock on this phone first") else Net.aside({ vault.bring(csv) ?: 0 }) { told(it.getOrDefault(0)) }
            }
        }
    }))
}
