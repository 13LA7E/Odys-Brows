package browser.constellations

import android.app.ActivityManager
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Outline
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.drawable.Drawable
import android.os.Handler
import android.os.HandlerThread
import android.os.PowerManager
import android.provider.Settings
import android.view.PixelCopy
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import kotlin.math.abs
import kotlin.math.exp

/** The bar, the pill, cards and what floats as frosted glass, and how things swing (B8). */
object Glass {
    /** 0 plain, 1 light, 2 full. */
    var level = 0; private set
    /** False on a weak phone and while the battery is saved: things only fade there. */
    var springs = true; private set

    /** Looks again at the setting and at the phone. True when the look is another one now. */
    fun look(c: Context): Boolean {
        val before = level
        val calm = c.getSystemService(PowerManager::class.java).isPowerSaveMode || c.getSystemService(ActivityManager::class.java).isLowRamDevice
        // Android's own "Reduce blur effects"; not every version lets an app read it.
        val clear = runCatching { Settings.Global.getInt(c.contentResolver, "disable_window_blurs", 0) == 1 }.getOrDefault(false)
        springs = !calm
        level = if (calm || clear) 0 else when (Prefs.glass) { "Full" -> 2; "Off" -> 0; else -> 1 }
        return level != before
    }

    /** The colour of the glass itself: the surface with a little of the accent in it. */
    fun body() = if (level == 0) Look.SURFACE else Look.blend(Look.SURFACE, Look.ACCENT, if (level == 2) .07f else .04f)
}

/**
 * What lies behind the glass, blurred. A copy of the strip under it at a tenth of its size, made when the page has moved and
 * never otherwise; it stays in memory. The glass's own colour is in it already, dark enough for words on it over any page.
 */
class Backdrop(private val page: ViewGroup, private val changed: () -> Unit) {
    var picture: Bitmap? = null; private set
    /** Where the picture belongs in the window. */
    val place = Rect()
    private val ui = Handler(android.os.Looper.getMainLooper())
    private var busy = false
    private var again = false
    private var age = 0
    private val at = IntArray(2)

    /** `area`, in the window: null when no glass lies over the page. */
    fun ask(area: Rect?) {
        if (Glass.level == 0 || area == null) { forget(); return }
        if (busy) { again = true; return }
        val s = (0 until page.childCount).map(page::getChildAt).filterIsInstance<SurfaceView>().firstOrNull() ?: return
        if (!s.holder.surface.isValid || s.width == 0) return
        s.getLocationInWindow(at)
        val from = Rect(area)
        if (!from.intersect(at[0], at[1], at[0] + s.width, at[1] + s.height)) { forget(); return }
        val to = Rect(from); from.offset(-at[0], -at[1])
        val small = Bitmap.createBitmap((from.width() / STEP).coerceAtLeast(2), (from.height() / STEP).coerceAtLeast(2), Bitmap.Config.ARGB_8888)
        busy = true; again = false
        val mine = age; val full = Glass.level == 2; val body = Glass.body()
        runCatching {
            PixelCopy.request(s, from, small, { result ->
                val fine = result == PixelCopy.SUCCESS
                if (fine) frost(small, full, body)
                ui.post {
                    busy = false
                    if (fine && mine == age) { picture = small; place.set(to); changed() }
                    if (again) ask(area)
                }
            }, worker)
        }.onFailure { busy = false }
    }

    /** Another page, or none: nothing of the one before stays in the glass. */
    fun forget() { age++; if (picture != null) { picture = null; changed() } }

    private companion object {
        const val STEP = 10
        val worker by lazy { Handler(HandlerThread("glass").apply { start() }.looper) }
    }
}

private fun frost(b: Bitmap, full: Boolean, body: Int) {
    val a = IntArray(b.width * b.height)
    b.getPixels(a, 0, b.width, 0, 0, b.width, b.height)
    frost(a, b.width, b.height, full, body)
    b.setPixels(a, 0, b.width, 0, 0, b.width, b.height)
}

private fun rgb(r: Int, g: Int, b: Int) = (255 shl 24) or (r shl 16) or (g shl 8) or b

/** Blurs, and mixes the glass's colour in. */
internal fun frost(a: IntArray, w: Int, h: Int, full: Boolean, body: Int) {
    val t = IntArray(w * h)
    repeat(2) { smear(a, t, w, h, 2); smear(t, a, h, w, 2) } // once along, once across: each turns the picture on its side
    // Over white, the brightest there is, words have 4.5 to 1 and more on both (GlassTest)
    val share = if (full) .50f else .28f; val dim = if (full) .35f else .50f
    val r0 = (body shr 16 and 255) * (1 - share); val g0 = (body shr 8 and 255) * (1 - share); val b0 = (body and 255) * (1 - share)
    for (i in a.indices) {
        val p = a[i]; val r = p shr 16 and 255; val g = p shr 8 and 255; val u = p and 255
        val grey = .3f * r + .59f * g + .11f * u
        fun tone(x: Int, base: Float) = (base + (grey + (x - grey) * 1.6f).coerceIn(0f, 255f) * dim * share).toInt()
        a[i] = rgb(tone(r, r0), tone(g, g0), tone(u, b0))
    }
}

/** A box blur along the rows of `from` (`w` wide), written into `to` turned by a quarter. */
private fun smear(from: IntArray, to: IntArray, w: Int, h: Int, far: Int) {
    val n = far * 2 + 1
    for (y in 0 until h) {
        var r = 0; var g = 0; var b = 0
        fun at(x: Int) = from[y * w + x.coerceIn(0, w - 1)]
        for (x in -far..far) { val p = at(x); r += p shr 16 and 255; g += p shr 8 and 255; b += p and 255 }
        for (x in 0 until w) {
            to[x * h + y] = rgb(r / n, g / n, b / n)
            val p = at(x - far); val q = at(x + far + 1)
            r += (q shr 16 and 255) - (p shr 16 and 255); g += (q shr 8 and 255) - (p shr 8 and 255); b += (q and 255) - (p and 255)
        }
    }
}

/** A pane of glass, drawn as the background of `on`. `radius` under 0: round at its ends. */
class Pane(private val on: View, private val radius: Float, private val behind: () -> Backdrop?) : Drawable() {
    /** Its shape now. The size of the view, unless something else was said. */
    val r = RectF()
    private var own = false
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private val shine = Paint(Paint.ANTI_ALIAS_FLAG)
    private val edge = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = on.dp(if (Glass.level == 0) .7f else 1f).coerceAtLeast(1f) }
    private val matrix = Matrix()
    private val at = IntArray(2)
    private var drawn: Bitmap? = null

    init { if (Glass.level > 0) { on.outlineAmbientShadowColor = Look.ACCENT; on.outlineSpotShadowColor = Look.blend(Look.BG, Look.ACCENT, if (Glass.level == 2) .7f else .4f) } }

    fun shape(l: Float, t: Float, r: Float, b: Float) { own = true; this.r.set(l, t, r, b); light(); invalidateSelf() }
    /** As large as the view again. */
    fun whole() { own = false; r.set(bounds); light(); invalidateSelf() }
    private fun round() = if (radius < 0) minOf(r.height(), r.width()) / 2 else minOf(radius, r.height() / 2, r.width() / 2)

    override fun onBoundsChange(b: Rect) { if (!own) { r.set(b); light() } }

    /** The light falls in from above. */
    private fun light() {
        if (r.height() <= 0) return
        if (Glass.level == 0) { edge.color = EDGE; return }
        val full = Glass.level == 2
        val tint = Look.blend(-1, Look.ACCENT, .45f) and 0xFFFFFF
        shine.shader = LinearGradient(0f, r.top, 0f, r.top + minOf(r.height(), on.dp(72f)), tint or ((if (full) 0x14 else 0x0D) shl 24), tint, Shader.TileMode.CLAMP)
        edge.shader = LinearGradient(0f, r.top, 0f, r.bottom, tint or ((if (full) 0x66 else 0x3A) shl 24), tint or ((if (full) 0x26 else 0x16) shl 24), Shader.TileMode.CLAMP)
    }

    override fun draw(canvas: Canvas) {
        if (r.isEmpty) return
        val q = round()
        val back = behind()
        val picture = back?.picture
        if (picture != null && Glass.level > 0) {
            if (picture !== drawn) { drawn = picture; fill.shader = BitmapShader(picture, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP) }
            on.getLocationInWindow(at)
            matrix.setScale(back.place.width() / picture.width.toFloat(), back.place.height() / picture.height.toFloat())
            matrix.postTranslate((back.place.left - at[0]).toFloat(), (back.place.top - at[1]).toFloat())
            fill.shader.setLocalMatrix(matrix)
        } else { drawn = null; fill.shader = null; fill.color = Glass.body() }
        canvas.drawRoundRect(r, q, q, fill)
        if (Glass.level > 0) canvas.drawRoundRect(r, q, q, shine)
        val i = edge.strokeWidth / 2
        canvas.drawRoundRect(r.left + i, r.top + i, r.right - i, r.bottom - i, q - i, q - i, edge)
    }

    override fun getOutline(o: Outline) { if (!r.isEmpty) o.setRoundRect(r.left.toInt(), r.top.toInt(), r.right.toInt(), r.bottom.toInt(), round()) }
    override fun setAlpha(a: Int) { fill.alpha = a }
    override fun setColorFilter(f: ColorFilter?) { fill.colorFilter = f }
    @Deprecated("Deprecated in Java") override fun getOpacity() = PixelFormat.TRANSLUCENT
}

/** The quiet words in this are made for glass. */
fun View.onGlass() {
    if (this is android.widget.TextView && currentTextColor == Look.MUTED) setTextColor(Look.QUIET)
    if (this is ViewGroup) for (i in 0 until childCount) getChildAt(i).onGlass()
}

/** How something gives way under a finger: pressed flat, wider while it is held, drawn along, and back with one small swing. */
class Jelly(private vararg val views: View, private val pivot: (View) -> Unit) {
    private val press = Spring(900f, .5f) { set() }
    private val held = Spring(40f, 1f) { set() }
    private val x = Spring(500f, .55f) { set() }
    private val y = Spring(500f, .55f) { set() }

    private fun set() {
        val p = press.at / 1000; val h = held.at / 1000; val along = x.at / 1000; val up = y.at / 1000
        for (v in views) {
            v.scaleX = 1 + .012f * p + .05f * h + .05f * abs(along) - .02f * up
            v.scaleY = 1 - .07f * p + .02f * h - .03f * abs(along) + .10f * up
            v.translationX = v.dp(14f) * along
        }
    }

    fun down() { if (!Motion.swings) return; views.forEach(pivot); press.run(1000f); held.run(1000f) }
    /** The further, the less it gives. */
    fun along(dx: Float, dy: Float) {
        if (!Motion.swings) return
        fun give(d: Float) = (if (d < 0) -1 else 1) * 1000 * (1 - exp(-abs(d) / views[0].dp(110f)))
        x.run(give(dx)); y.run(give(dy).coerceAtLeast(-300f))
    }
    fun free() { for (s in listOf(press, held, x, y)) s.run(0f) }
}
