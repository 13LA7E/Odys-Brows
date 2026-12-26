package browser.constellations

import android.Manifest
import android.view.Gravity
import android.widget.LinearLayout
import org.json.JSONObject

/** Your devices: scanning a computer's code, and the computers this phone knows. */
fun MainActivity.devicesPage() = sheets.open(DEVICES) {
    val known = Link.computers()
    val waits = pairing
    if (waits != null) { words(waits, 15f, Look.TEXT); return@open }
    words(if (known.isEmpty()) "On your computer, open Settings, then Devices, and scan the code there." else "Connected directly, encrypted between your devices. There is no server in between.")
    Link.begin(context)
    if (known.isNotEmpty()) switch("Open tabs", "See and send tabs both ways. Private tabs are never included.", Prefs.syncTabs) { Prefs.syncTabs = it; Shared.tidy() }
    if (known.isNotEmpty()) {
        switch("Bookmarks", "The same list everywhere. Deleting one counts everywhere.", Prefs.syncMarks) { Prefs.syncMarks = it }
        if (Prefs.clearHistory) row("History", "Not shared, because this phone clears its history when you close the app (Settings, Privacy).")
        else switch("History", "The last 90 days, then everything new. Forgetting a page counts everywhere.", Prefs.syncVisits) { Prefs.syncVisits = it }
        if (Shared.clocks) words("The clocks of this phone and a computer are more than a day apart. Bookmarks and history sync again when both are right.", 13f)
    }
    for (c in known) {
        val r = row(c.name, seen(c), Icon(context, Look.LAPTOP, 20, Look.SOFT), act = { computer(c) })
        // Whether it is there right now.
        Net.aside({ Link.call(c).use { it.ask(JSONObject().put("do", "ping")) } }) { got ->
            if (!r.isAttachedToWindow) return@aside
            val note = when { got.isSuccess -> "Here now"; got.exceptionOrNull() is Link.Refused -> "It no longer knows this phone. Remove it and scan its code again."; else -> seen(c) + ". Not reachable now" }
            ((r.getChildAt(1) as LinearLayout).getChildAt(1) as android.widget.TextView).text = note
            r.contentDescription = "${c.name}, $note"
        }
    }
    button(if (known.isEmpty()) "Scan the code" else "Add another computer", known.isEmpty()) { scan() }
    if (known.isEmpty()) words("Open tabs, bookmarks and the history of the last 90 days are then shared. Each can be switched off, on the computer before and here afterwards. Encrypted between your devices, with no server of ours in between.", 13f)
}
/** What is said while a computer is being asked. */
private var pairing: String? = null
private fun MainActivity.pairing(words: String?) { pairing = words; if (sheets.top == DEVICES) sheets.refresh() }
const val DEVICES = "Your devices"

private fun seen(c: Link.Computer) = "Last connected ${ago(c.seen / 1000)}"

private fun MainActivity.computer(c: Link.Computer) = cards.open(cards.column().apply {
    fun item(icon: String, name: String, act: () -> Unit) = addView(cards.item(Icon(context, icon, 20, Look.SOFT), name) { cards.close(true); act() })
    if (Prefs.syncTabs) item(Look.LAPTOP, "What is open there") { tabsOn(c.id) }
    item(Look.TRASH, "Remove") { remove(c) }
})

private fun MainActivity.remove(c: Link.Computer) = cards.question("Remove “${c.name}”?", "This phone and that computer no longer connect. What each already has stays there.", buttons = listOf("Cancel" to {}, "Remove" to {
    Net.aside({ Link.leave(c) }) { Shared.tidy(); if (sheets.top == DEVICES) sheets.refresh() }
}))

private fun MainActivity.scan() = askAndroid(listOf(Manifest.permission.CAMERA)) { yes ->
    if (!yes) say("Without the camera the code can’t be scanned") else sheets.open("Scan the code") {
        words("Point the camera at the code on your computer’s screen.")
        val side = resources.displayMetrics.run { minOf(widthPixels - dp(48), heightPixels / 2) } // whole also when the phone lies sideways
        addView(Scan(this@scan, { text -> sheets.back(); scanned(text) }) { sheets.back(); say("The camera can’t be used now") }, LinearLayout.LayoutParams(side, side).apply { gravity = Gravity.CENTER_HORIZONTAL; topMargin = dp(12); bottomMargin = dp(16) })
        words("The phone and the computer have to be in the same Wi-Fi.", 13f)
    }
}

/** What a code said. */
private fun MainActivity.scanned(text: String) {
    val code = Link.read(text) ?: return say("That is not a code from Constellations")
    if (pairing != null) return
    Link.begin(this)
    pairing("Connecting…")
    Net.aside({ Link.pair(code) { Net.main { if (pairing != null) pairing("Now say yes on the computer.") } } }) { r ->
        pairing(null)
        val e = r.exceptionOrNull()
        say(when {
            e == null -> "Connected with “${r.getOrThrow().name}”"
            e is Link.Refused && e.why == "code" -> "That code no longer works. Show a new one on the computer"
            e is Link.Refused && e.why == "refused" -> "The computer said no"
            e is Link.Refused -> "The computer did not let this phone in"
            else -> "The computer can’t be reached. Are both in the same Wi-Fi?"
        })
    }
}
