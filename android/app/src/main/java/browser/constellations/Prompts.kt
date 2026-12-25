package browser.constellations

import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.widget.EditText
import android.widget.LinearLayout
import org.mozilla.geckoview.AllowOrDeny
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoSession.PromptDelegate
import org.mozilla.geckoview.GeckoSession.PromptDelegate.AuthPrompt
import org.mozilla.geckoview.GeckoSession.PromptDelegate.BasePrompt
import org.mozilla.geckoview.GeckoSession.PromptDelegate.ButtonPrompt
import org.mozilla.geckoview.GeckoSession.PromptDelegate.ChoicePrompt
import org.mozilla.geckoview.GeckoSession.PromptDelegate.DateTimePrompt
import org.mozilla.geckoview.GeckoSession.PromptDelegate.PromptResponse
import java.util.Calendar
import java.util.Locale

/** Questions a page asks: messages, lists, dates, files, sign-in windows. Each one says which site asks. */
class Prompts(private val tab: Tab, private val ui: MainActivity) : PromptDelegate {
    private val cards get() = ui.cards
    private val who get() = Address.site(tab.url).ifEmpty { "This page" }

    /** Shows it, or says no at once when another tab is in front. The answer is given exactly once. */
    private fun ask(p: BasePrompt, show: (answer: (PromptResponse) -> Unit, no: () -> Unit) -> Unit): GeckoResult<PromptResponse> {
        val r = GeckoResult<PromptResponse>()
        var done = false
        val answer = { a: PromptResponse -> if (!done) { done = true; r.complete(a) } }
        if (!ui.isShown(tab)) answer(p.dismiss()) else {
            p.delegate = object : PromptDelegate.PromptInstanceDelegate { override fun onPromptDismiss(gone: BasePrompt) { if (!done) cards.close() } }
            show(answer) { answer(p.dismiss()) }
        }
        return r
    }

    override fun onAlertPrompt(s: GeckoSession, p: PromptDelegate.AlertPrompt) = ask(p) { _, no -> cards.question("$who says", p.message ?: "", buttons = listOf("OK" to no), closed = no) }

    override fun onButtonPrompt(s: GeckoSession, p: ButtonPrompt) = ask(p) { answer, no ->
        cards.question("$who asks", p.message ?: "", buttons = listOf("Cancel" to { answer(p.confirm(ButtonPrompt.Type.NEGATIVE)) }, "OK" to { answer(p.confirm(ButtonPrompt.Type.POSITIVE)) }), closed = no)
    }

    override fun onTextPrompt(s: GeckoSession, p: PromptDelegate.TextPrompt) = ask(p) { answer, no ->
        val f = cards.field("", p.defaultValue ?: "")
        cards.question("$who asks", p.message ?: "", listOf(f), listOf("Cancel" to no, "OK" to { answer(p.confirm(f.text.toString())) }), no)
    }

    override fun onAuthPrompt(s: GeckoSession, p: AuthPrompt) = ask(p) { answer, no ->
        val only = p.authOptions.flags and AuthPrompt.AuthOptions.Flags.ONLY_PASSWORD != 0
        val name = cards.field("Name", p.authOptions.username ?: "")
        val word = cards.field("Password", secret = true)
        val from = Address.site(p.authOptions.uri ?: "").ifEmpty { who }
        val plain = p.authOptions.uri?.startsWith("http://") == true
        cards.question("Sign in to $from", if (plain) "This connection isn’t encrypted: others can read the password." else "", if (only) listOf(word) else listOf<EditText>(name, word),
            listOf("Cancel" to no, "Sign in" to { answer(if (only) p.confirm(word.text.toString()) else p.confirm(name.text.toString(), word.text.toString())) }), no)
    }

    override fun onBeforeUnloadPrompt(s: GeckoSession, p: PromptDelegate.BeforeUnloadPrompt): GeckoResult<PromptResponse> {
        if (!ui.isShown(tab)) return GeckoResult.fromValue(p.confirm(AllowOrDeny.ALLOW))
        return ask(p) { answer, no -> cards.question("Leave this page?", "What you entered may not be saved.", buttons = listOf("Stay" to { answer(p.confirm(AllowOrDeny.DENY)) }, "Leave" to { answer(p.confirm(AllowOrDeny.ALLOW)) }), closed = no) }
    }

    override fun onRepostConfirmPrompt(s: GeckoSession, p: PromptDelegate.RepostConfirmPrompt) = ask(p) { answer, no ->
        cards.question("Send the form again?", "Loading this page again repeats what was sent, such as an order.", buttons = listOf("Cancel" to { answer(p.confirm(AllowOrDeny.DENY)) }, "Send again" to { answer(p.confirm(AllowOrDeny.ALLOW)) }), closed = no)
    }

    override fun onPopupPrompt(s: GeckoSession, p: PromptDelegate.PopupPrompt): GeckoResult<PromptResponse> = ask(p) { answer, no ->
        cards.question("$who wants to open a window", Address.site(p.targetUri ?: "").ifEmpty { "An empty window" }, buttons = listOf("Allow" to { answer(p.confirm(AllowOrDeny.ALLOW)) }, "Block" to { answer(p.confirm(AllowOrDeny.DENY)) }), closed = no)
    }

    override fun onChoicePrompt(s: GeckoSession, p: ChoicePrompt) = ask(p) { answer, no ->
        val many = p.type == ChoicePrompt.Type.MULTIPLE
        val col = cards.column().apply { setPadding(0, ui.dp(8), 0, ui.dp(8)) }
        val chosen = LinkedHashSet<String>()
        fun add(list: Array<ChoicePrompt.Choice>, group: Boolean) {
            for (c in list) {
                val inner = c.items
                if (c.separator) { col.addView(cards.line()); continue }
                if (inner != null) { col.addView(ui.text(c.label, 12.5f, Look.MUTED).apply { setPadding(ui.dp(18), ui.dp(12), ui.dp(18), ui.dp(4)) }); add(inner, true); continue }
                if (c.selected) chosen += c.id
                val mark = android.widget.ImageView(ui).apply { setImageDrawable(ui.star(14)); visibility = if (c.selected) android.view.View.VISIBLE else android.view.View.INVISIBLE }
                val row = cards.item(null, c.label, right = mark, spoken = if (c.selected) "${c.label}, chosen" else c.label) {
                    if (c.disabled) return@item
                    if (!many) { cards.close(true); answer(p.confirm(c.id)) } else { if (!chosen.remove(c.id)) chosen += c.id; mark.visibility = if (c.id in chosen) android.view.View.VISIBLE else android.view.View.INVISIBLE }
                }
                if (c.disabled) row.alpha = .4f
                if (group) row.setPadding(ui.dp(30), 0, ui.dp(18), 0)
                col.addView(row, LinearLayout.LayoutParams(-1, -2))
            }
        }
        add(p.choices, false)
        if (many) col.addView(cards.item(null, "Done") { cards.close(true); answer(p.confirm(chosen.toTypedArray())) }.apply { (getChildAt(0) as android.widget.TextView).setTextColor(Look.ACCENT) })
        cards.open(col, closed = no)
    }

    override fun onDateTimePrompt(s: GeckoSession, p: DateTimePrompt): GeckoResult<PromptResponse> = ask(p) { answer, no ->
        val now = Calendar.getInstance()
        val old = Regex("\\d+").findAll(p.defaultValue ?: "").map { it.value.toInt() }.toList()
        fun time(before: String, h: Int?, m: Int?) = TimePickerDialog(ui, { _, a, b -> answer(p.confirm(before + String.format(Locale.ROOT, "%02d:%02d", a, b))) }, h ?: now.get(Calendar.HOUR_OF_DAY), m ?: now.get(Calendar.MINUTE), android.text.format.DateFormat.is24HourFormat(ui)).apply { setOnCancelListener { no() } }.show()
        fun date(then: (Int, Int, Int) -> Unit) = DatePickerDialog(ui, { _, y, m, d -> then(y, m + 1, d) }, old.getOrNull(0) ?: now.get(Calendar.YEAR), (old.getOrNull(1) ?: (now.get(Calendar.MONTH) + 1)) - 1, old.getOrNull(2) ?: now.get(Calendar.DAY_OF_MONTH)).apply { setOnCancelListener { no() } }.show()
        when (p.type) {
            DateTimePrompt.Type.DATE -> date { y, m, d -> answer(p.confirm(String.format(Locale.ROOT, "%04d-%02d-%02d", y, m, d))) }
            DateTimePrompt.Type.MONTH -> date { y, m, _ -> answer(p.confirm(String.format(Locale.ROOT, "%04d-%02d", y, m))) }
            DateTimePrompt.Type.TIME -> time("", old.getOrNull(0), old.getOrNull(1))
            DateTimePrompt.Type.DATETIME_LOCAL -> date { y, m, d -> time(String.format(Locale.ROOT, "%04d-%02d-%02dT", y, m, d), old.getOrNull(3), old.getOrNull(4)) }
            else -> { val f = cards.field("2026-W52", p.defaultValue ?: ""); cards.question("Which week?", "Year and week, such as 2026-W52", listOf(f), listOf("Cancel" to no, "OK" to { answer(p.confirm(f.text.toString())) }), no) }
        }
    }

    override fun onFilePrompt(s: GeckoSession, p: PromptDelegate.FilePrompt): GeckoResult<PromptResponse> = ask(p) { answer, no ->
        val many = p.type == PromptDelegate.FilePrompt.Type.MULTIPLE
        if (p.type == PromptDelegate.FilePrompt.Type.FOLDER) no() else ui.pickFiles(p.mimeTypes?.filter { '/' in it }?.toTypedArray() ?: emptyArray(), many) { files ->
            if (files.isEmpty()) no() else answer(if (many) p.confirm(ui, files.toTypedArray()) else p.confirm(ui, files[0]))
        }
    }

    override fun onSharePrompt(s: GeckoSession, p: PromptDelegate.SharePrompt): GeckoResult<PromptResponse> = ask(p) { answer, _ ->
        ui.share(listOfNotNull(p.text, p.uri).joinToString("\n"), p.title)
        answer(p.confirm(PromptDelegate.SharePrompt.Result.SUCCESS))
    }
}
