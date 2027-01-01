package browser.constellations

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.drawable.Drawable
import android.os.Bundle
import android.text.TextPaint
import android.text.TextUtils
import android.util.TypedValue
import android.view.View
import android.widget.RemoteViews
import org.json.JSONArray
import org.json.JSONObject

/**
 * The bar on the home screen; made taller, with the open tabs above it as a trail, what plays while the app is away, and ways
 * to its pages. What it shows was noted down when the app was left, so drawing it starts nothing. Private tabs and sites that are to be forgotten are never on it.
 */
class Widget : AppWidgetProvider() {
    override fun onUpdate(c: Context, m: AppWidgetManager, ids: IntArray) { Prefs.open(c); for (id in ids) put(c, m, id) }
    override fun onAppWidgetOptionsChanged(c: Context, m: AppWidgetManager, id: Int, o: Bundle) { Prefs.open(c); put(c, m, id) }

    companion object {
        const val FRESH = "browser.constellations.FRESH"
        const val HIDDEN = "browser.constellations.HIDDEN"
        const val TAB = "browser.constellations.TAB"
        /** One of the app's own pages. */
        const val PAGE = "browser.constellations.PAGE"
        private const val BAR = 56
        private const val ROW = 44
        private const val PLAYS = 52
        private const val WAYS = 60

        private fun all(c: Context) = AppWidgetManager.getInstance(c).let { m -> m to m.getAppWidgetIds(ComponentName(c, Widget::class.java)) }

        /** When the app is left. */
        fun note(c: Context, tabs: Tabs) {
            val gone = Prefs.forgetSites
            val space = tabs.shown
            val rows = if (Prefs.hideInRecents) emptyList() else tabs.tree(space).filter { (t, _) -> !t.isHome && Address.site(t.url).let { h -> gone.none { h == it || h.endsWith(".$it") } } }
            val here = tabs.lastIn(space)
            val now = JSONObject().put("space", space).put("rows", JSONArray(rows.map { (t, _) -> JSONObject().put("id", t.id).put("name", t.name.take(80)).put("site", Address.site(t.url).take(60)).put("here", t.id == here) })).toString()
            // The colours are not in it: they may be new although the tabs are the same.
            Prefs.note("widget", now)
            val (m, ids) = all(c)
            for (id in ids) put(c, m, id)
        }

        private var shown: List<Any?>? = null
        /** What plays while the app is away, or nothing any more. Only what would look different is drawn. */
        fun plays(c: Context, p: Playing?) {
            val now = p?.takeIf { !it.hidden && !Prefs.hideInRecents }?.let { listOf(it.title, it.from, it.going, it.hasNext) }
            if (now == shown) return
            shown = now
            val (m, ids) = all(c)
            for (id in ids) put(c, m, id)
        }

        /** Asks the home screen to take one. False when it can't be asked. */
        fun offer(c: Context) = AppWidgetManager.getInstance(c).let { it.isRequestPinAppWidgetSupported && it.requestPinAppWidget(ComponentName(c, Widget::class.java), null, null) }

        private fun go(c: Context, action: String, tab: Int = 0) = PendingIntent.getActivity(c, tab, Intent(c, MainActivity::class.java).setAction(action).putExtra("tab", tab), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)

        private fun put(c: Context, m: AppWidgetManager, id: Int) {
            val o = m.getAppWidgetOptions(id)
            // Held upright a phone gives the smallest width and the largest height.
            val upright = c.resources.configuration.let { it.screenHeightDp >= it.screenWidthDp }
            val w = o.getInt(if (upright) AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH else AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH)
            val h = o.getInt(if (upright) AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT else AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT)
            val noted = runCatching { JSONObject(Prefs.note("widget")) }.getOrDefault(JSONObject())
            Glass.look(c)
            val own = Prefs.spaces.getOrNull(noted.optInt("space"))
            val theme = own?.theme?.ifEmpty { null } ?: Prefs.theme
            Look.asif(theme, own?.accent?.ifEmpty { null } ?: if (theme == "Default") Prefs.accent else "") { m.updateAppWidget(id, draw(c, noted, w, h)) }
        }

        private fun draw(c: Context, noted: JSONObject, w: Int, h: Int): RemoteViews {
            val v = RemoteViews(c.packageName, R.layout.widget)
            // Android lets no widget blur what is behind it: the wallpaper shines through a little, and is never so bright that words are lost.
            val clear = when (Glass.level) { 2 -> 0xC8; 1 -> 0xDE; else -> 0xFF }
            val rim = if (Glass.level == 0) View.GONE else View.VISIBLE
            val quiet = Look.QUIET
            v.setInt(R.id.pill, "setColorFilter", Glass.body()); v.setViewVisibility(R.id.rim, rim)
            for (i in listOf(R.id.rim, R.id.edge)) v.setInt(i, "setColorFilter", Look.blend(-1, Look.ACCENT, .45f))
            v.setContentDescription(R.id.hint, HINT)
            v.setImageViewBitmap(R.id.star, c.star(22).drawn()); v.setImageViewBitmap(R.id.moon, Icon(c, Look.MOON, 20, Look.SOFT).drawn())
            v.setOnClickPendingIntent(R.id.star, go(c, Intent.ACTION_MAIN)); v.setOnClickPendingIntent(R.id.hint, go(c, FRESH)); v.setOnClickPendingIntent(R.id.moon, go(c, HIDDEN))
            val moon = w !in 1..179
            v.setViewVisibility(R.id.moon, if (moon) View.VISIBLE else View.GONE)
            val playing = shown
            val space = h - BAR - 28
            val plays = playing != null && space >= PLAYS
            val ways = space - (if (plays) PLAYS else 0) >= WAYS + 2 * ROW
            val room = (space - (if (plays) PLAYS else 0) - if (ways) WAYS else 0) / ROW
            val tall = room >= 1 || plays
            v.setInt(R.id.pill, "setImageAlpha", if (tall) 0xFF else clear)
            v.setViewVisibility(R.id.plays, if (plays) View.VISIBLE else View.GONE); v.setViewVisibility(R.id.ways, if (ways) View.VISIBLE else View.GONE)
            v.setViewVisibility(R.id.sky, if (tall) View.VISIBLE else View.GONE); v.setViewVisibility(R.id.edge, if (tall) rim else View.GONE)
            v.setViewVisibility(R.id.back, if (tall) View.VISIBLE else View.GONE); v.setViewVisibility(R.id.trail, if (tall) View.VISIBLE else View.GONE)
            v.removeAllViews(R.id.trail)
            val edge = if (tall) c.dp(8) else 0
            v.setViewPadding(R.id.bar, edge, 0, edge, edge)
            v.setImageViewBitmap(R.id.hint, words(c, HINT, quiet, w - (if (tall) 16 else 0) - (if (moon) 104 else 56), BAR))
            if (!tall) return v
            v.setInt(R.id.back, "setColorFilter", Look.BG); v.setInt(R.id.back, "setImageAlpha", clear)
            v.setImageViewBitmap(R.id.sky, sky(w, h))
            if (plays) {
                val (title, from, going, next) = playing!!
                v.setImageViewBitmap(R.id.turn, ring(c, if (going == true) Look.PAUSE else Look.PLAY)); v.setContentDescription(R.id.turn, if (going == true) "Pause" else "Play")
                v.setOnClickPendingIntent(R.id.turn, sound(c, "turn")); v.setOnClickPendingIntent(R.id.next, sound(c, "next"))
                v.setViewVisibility(R.id.next, if (next == true) View.VISIBLE else View.GONE); v.setImageViewBitmap(R.id.next, Icon(c, Look.NEXT, 20, Look.SOFT).drawn())
                v.setImageViewBitmap(R.id.song, words(c, "$title", Look.TEXT, w - 72 - (if (next == true) 48 else 0), PLAYS, "$from", quiet, below = true)); v.setContentDescription(R.id.song, listOf(title, from).filter { "$it".isNotEmpty() }.joinToString(", "))
                v.setOnClickPendingIntent(R.id.song, PendingIntent.getActivity(c, 2, Intent(c, MainActivity::class.java).setAction(Sound.PLAYER), PendingIntent.FLAG_IMMUTABLE))
            }
            if (ways) for ((i, at) in listOf(R.id.marks to Look.BOOK, R.id.past to Look.CLOCK, R.id.loads to Look.SAVE, R.id.asks to Look.STAR).withIndex()) {
                v.setImageViewBitmap(at.first, Icon(c, at.second, 20, Look.SOFT).drawn()); v.setOnClickPendingIntent(at.first, go(c, PAGE, i))
            }
            val list = noted.optJSONArray("rows") ?: JSONArray()
            val at = (0 until list.length()).find { list.getJSONObject(it).optBoolean("here") } ?: 0
            // Those around the one that is open.
            val first = (at - room / 2).coerceIn(0, maxOf(0, list.length() - room))
            val last = minOf(list.length(), first + room)
            for (i in first until last) {
                val t = list.getJSONObject(i); val here = t.optBoolean("here")
                val r = RemoteViews(c.packageName, R.layout.widget_tab)
                r.setContentDescription(R.id.row, t.optString("name")); r.setImageViewBitmap(R.id.name, words(c, t.optString("name"), if (here) Look.TEXT else Look.SOFT, w - 72, ROW, if (w >= 240) t.optString("site") else "", quiet))
                if (here) r.setInt(R.id.row, "setBackgroundResource", R.drawable.here)
                r.setImageViewBitmap(R.id.node, node(c, here, i > 0, i < list.length() - 1))
                r.setOnClickPendingIntent(R.id.row, go(c, TAB, t.optInt("id")))
                v.addView(R.id.trail, r)
            }
            if (list.length() == 0) v.addView(R.id.trail, RemoteViews(c.packageName, R.layout.widget_tab).apply {
                setContentDescription(R.id.row, "New tab"); setImageViewBitmap(R.id.name, words(c, "New tab", quiet, w - 72, ROW)); setImageViewBitmap(R.id.node, node(c, false, up = false, down = false)); setOnClickPendingIntent(R.id.row, go(c, FRESH))
            })
            return v
        }

        private fun Drawable.drawn(): Bitmap = Bitmap.createBitmap(intrinsicWidth, intrinsicHeight, Bitmap.Config.ARGB_8888).also { setBounds(0, 0, it.width, it.height); draw(Canvas(it)) }

        /** Drawn here, because a home screen shows an app's own letters only as a picture. Sizes in dp. */
        private fun words(c: Context, text: String, color: Int, wide: Int, high: Int, second: String = "", quiet: Int = 0, below: Boolean = false): Bitmap {
            val p = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color; typeface = Look.font(c, 400); textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 15f, c.resources.displayMetrics) }
            val b = Bitmap.createBitmap(c.dp(wide.coerceIn(40, 800)), c.dp(high), Bitmap.Config.ARGB_8888)
            fun put(t: String, x: Float, room: Float, y: Float) = Canvas(b).drawText(TextUtils.ellipsize(t, p, room, TextUtils.TruncateAt.END).toString(), x, y - (p.ascent() + p.descent()) / 2, p)
            val middle = b.height / 2f
            if (below && second.isNotEmpty()) { put(text, 0f, b.width.toFloat(), middle - c.dp(9f)); p.textSize *= .84f; p.color = quiet; put(second, 0f, b.width.toFloat(), middle + c.dp(10f)); return b }
            // The name goes first; the site takes what is left, a third at most.
            val small = TextPaint(p).apply { textSize *= .84f }
            val most = b.width / 3f; val needs = if (second.isEmpty()) 0f else minOf(small.measureText(second), most)
            put(text, 0f, b.width - if (needs > 0) needs + c.dp(20f) else 0f, middle)
            if (needs > 0) { p.textSize = small.textSize; p.color = quiet; put(second, b.width - needs - c.dp(8f), needs + 1, middle) }
            return b
        }

        private fun sound(c: Context, what: String) = PendingIntent.getForegroundService(c, if (what == "turn") 20 else 21, Intent(c, Sound::class.java).setAction(what), PendingIntent.FLAG_IMMUTABLE)

        /** A few faint stars behind it, always the same ones. At one point for each dp: they are soft anyway. */
        private fun sky(w: Int, h: Int): Bitmap {
            val b = Bitmap.createBitmap(w.coerceIn(40, 800), h.coerceIn(40, 800), Bitmap.Config.ARGB_8888); val to = Canvas(b)
            val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Look.STAR_LIGHT }; val luck = java.util.Random(7)
            repeat(b.width * b.height / 2600) { p.alpha = 18 + luck.nextInt(60); to.drawCircle(luck.nextFloat() * b.width, luck.nextFloat() * b.height, .5f + luck.nextFloat() * .7f, p) }
            return b
        }

        /** The button of what plays, as in the app's pill. */
        private fun ring(c: Context, sign: String): Bitmap {
            val b = Bitmap.createBitmap(c.dp(40), c.dp(40), Bitmap.Config.ARGB_8888); val to = Canvas(b); val m = b.width / 2f
            to.drawCircle(m, m, m - c.dp(2f), Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = c.dp(2f); color = Look.accent(0x99) })
            val s = c.dp(9); Icon(c, sign, 18, Look.TEXT).apply { setBounds((m - s).toInt(), (m - s).toInt(), (m + s).toInt(), (m + s).toInt()) }.draw(to)
            return b
        }

        /** A tab's star on its piece of the line, as in the trail. */
        private fun node(c: Context, here: Boolean, up: Boolean, down: Boolean): Bitmap {
            val b = Bitmap.createBitmap(c.dp(40), c.dp(ROW), Bitmap.Config.ARGB_8888); val to = Canvas(b)
            val x = b.width / 2f; val y = b.height / 2f
            val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x29FFFFFF; strokeWidth = c.dp(1f) }
            val r = c.dp(if (here) 12f else 6f)
            if (up) to.drawLine(x, 0f, x, y - r, p)
            if (down) to.drawLine(x, y + r, x, b.height.toFloat(), p)
            if (here) {
                p.style = Paint.Style.STROKE; p.color = Look.accent(0x66); to.drawCircle(x, y, r - c.dp(.5f), p)
                val s = c.dp(8); c.star(16).apply { setBounds((x - s).toInt(), (y - s).toInt(), (x + s).toInt(), (y + s).toInt()) }.draw(to)
            } else { p.style = Paint.Style.FILL; p.color = Look.NODE; to.drawCircle(x, y, c.dp(3.5f), p) }
            return b
        }
    }
}
