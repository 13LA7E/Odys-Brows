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
 * The bar on the home screen; made taller, with the open tabs above it as a trail. What it shows was noted down when the
 * app was left, so drawing it starts nothing. Private tabs and sites that are to be forgotten are never on it.
 */
class Widget : AppWidgetProvider() {
    override fun onUpdate(c: Context, m: AppWidgetManager, ids: IntArray) { Prefs.open(c); for (id in ids) put(c, m, id) }
    override fun onAppWidgetOptionsChanged(c: Context, m: AppWidgetManager, id: Int, o: Bundle) { Prefs.open(c); put(c, m, id) }

    companion object {
        const val FRESH = "browser.constellations.FRESH"
        const val HIDDEN = "browser.constellations.HIDDEN"
        const val TAB = "browser.constellations.TAB"
        private const val BAR = 56
        private const val ROW = 44

        private fun all(c: Context) = AppWidgetManager.getInstance(c).let { m -> m to m.getAppWidgetIds(ComponentName(c, Widget::class.java)) }

        /** When the app is left. */
        fun note(c: Context, tabs: Tabs) {
            val gone = Prefs.forgetSites
            val space = tabs.shown
            val rows = if (Prefs.hideInRecents) emptyList() else tabs.tree(space).filter { (t, _) -> !t.isHome && Address.site(t.url).let { h -> gone.none { h == it || h.endsWith(".$it") } } }
            val here = tabs.lastIn(space)
            val now = JSONObject().put("space", space).put("rows", JSONArray(rows.map { (t, _) -> JSONObject().put("id", t.id).put("name", t.name.take(80)).put("here", t.id == here) })).toString()
            // The colours are not in it: they may be new although the tabs are the same.
            Prefs.note("widget", now)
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
            val own = Prefs.spaces.getOrNull(noted.optInt("space"))
            val theme = own?.theme?.ifEmpty { null } ?: Prefs.theme
            Look.asif(theme, own?.accent?.ifEmpty { null } ?: if (theme == "Default") Prefs.accent else "") { m.updateAppWidget(id, draw(c, noted, w, h)) }
        }

        private fun draw(c: Context, noted: JSONObject, w: Int, h: Int): RemoteViews {
            val v = RemoteViews(c.packageName, R.layout.widget)
            v.setInt(R.id.pill, "setColorFilter", Look.SURFACE)
            v.setContentDescription(R.id.hint, HINT)
            v.setImageViewBitmap(R.id.star, c.star(22).drawn()); v.setImageViewBitmap(R.id.moon, Icon(c, Look.MOON, 20, Look.SOFT).drawn())
            v.setOnClickPendingIntent(R.id.star, go(c, Intent.ACTION_MAIN)); v.setOnClickPendingIntent(R.id.hint, go(c, FRESH)); v.setOnClickPendingIntent(R.id.moon, go(c, HIDDEN))
            val moon = w !in 1..179
            v.setViewVisibility(R.id.moon, if (moon) View.VISIBLE else View.GONE)
            val room = (h - BAR - 28) / ROW
            val tall = room >= 1
            v.setViewVisibility(R.id.back, if (tall) View.VISIBLE else View.GONE); v.setViewVisibility(R.id.trail, if (tall) View.VISIBLE else View.GONE)
            v.removeAllViews(R.id.trail)
            val edge = if (tall) c.dp(8) else 0
            v.setViewPadding(R.id.bar, edge, 0, edge, edge)
            v.setImageViewBitmap(R.id.hint, words(c, HINT, Look.MUTED, w - (if (tall) 16 else 0) - (if (moon) 104 else 56), BAR))
            if (!tall) return v
            v.setInt(R.id.back, "setColorFilter", Look.BG)
            val list = noted.optJSONArray("rows") ?: JSONArray()
            val at = (0 until list.length()).find { list.getJSONObject(it).optBoolean("here") } ?: 0
            // Those around the one that is open.
            val first = (at - room / 2).coerceIn(0, maxOf(0, list.length() - room))
            val last = minOf(list.length(), first + room)
            for (i in first until last) {
                val t = list.getJSONObject(i); val here = t.optBoolean("here")
                val r = RemoteViews(c.packageName, R.layout.widget_tab)
                r.setContentDescription(R.id.row, t.optString("name")); r.setImageViewBitmap(R.id.name, words(c, t.optString("name"), if (here) Look.TEXT else Look.SOFT, w - 72, ROW))
                r.setImageViewBitmap(R.id.node, node(c, here, i > 0, i < list.length() - 1))
                r.setOnClickPendingIntent(R.id.row, go(c, TAB, t.optInt("id")))
                v.addView(R.id.trail, r)
            }
            if (list.length() == 0) v.addView(R.id.trail, RemoteViews(c.packageName, R.layout.widget_tab).apply {
                setContentDescription(R.id.row, "New tab"); setImageViewBitmap(R.id.name, words(c, "New tab", Look.MUTED, w - 72, ROW)); setImageViewBitmap(R.id.node, node(c, false, up = false, down = false)); setOnClickPendingIntent(R.id.row, go(c, FRESH))
            })
            return v
        }

        private fun Drawable.drawn(): Bitmap = Bitmap.createBitmap(intrinsicWidth, intrinsicHeight, Bitmap.Config.ARGB_8888).also { setBounds(0, 0, it.width, it.height); draw(Canvas(it)) }

        /** Drawn here, because a home screen shows an app's own letters only as a picture. Sizes in dp. */
        private fun words(c: Context, text: String, color: Int, wide: Int, high: Int): Bitmap {
            val p = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color; typeface = Look.font(c, 400); textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 15f, c.resources.displayMetrics) }
            val b = Bitmap.createBitmap(c.dp(wide.coerceIn(40, 800)), c.dp(high), Bitmap.Config.ARGB_8888)
            Canvas(b).drawText(TextUtils.ellipsize(text, p, b.width.toFloat(), TextUtils.TruncateAt.END).toString(), 0f, (b.height - p.ascent() - p.descent()) / 2, p)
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
