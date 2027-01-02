package browser.constellations

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.ImageView
import android.widget.TextView
import androidx.core.graphics.PathParser

/** Colours, type, icons and small building blocks. The numbers are those of docs/DESIGN.md and docs/MOBILE.md. */
object Look {
    class Theme(val bg: Int, val surface: Int, val text: Int, val accent: Int, val star: Int)
    /** The desktop's themes (`ui/themes.js`). */
    val THEMES = linkedMapOf(
        "Void" to Theme(0xFF000000.toInt(), 0xFF141414.toInt(), 0xFFE8E8E8.toInt(), -1, -1),
        "Nebula" to Theme(0xFF03000A.toInt(), 0xFF170F3A.toInt(), 0xFFECE8FF.toInt(), 0xFF7AA2FF.toInt(), 0xFFD9D2FF.toInt()),
        "Aurora" to Theme(0xFF000204.toInt(), 0xFF0B1B18.toInt(), 0xFFE4F5EE.toInt(), 0xFF3FE0A0.toInt(), 0xFFF2FFFA.toInt()),
        "Lagoon" to Theme(0xFF000000.toInt(), 0xFF0A2226.toInt(), 0xFFE0F5F1.toInt(), 0xFF2EE6C8.toInt(), 0xFFEAFFFB.toInt()),
        "Ember" to Theme(0xFF050200.toInt(), 0xFF20110A.toInt(), 0xFFF6E9E0.toInt(), 0xFFFF8A3D.toInt(), 0xFFFFF1E6.toInt()),
        "Graphite" to Theme(0xFF0B0C0E.toInt(), 0xFF1C1F24.toInt(), 0xFFE6E8EB.toInt(), 0xFF9BB0C6.toInt(), 0xFFDFE6EE.toInt()))

    var BG = 0; private set
    var SURFACE = 0; private set
    var TEXT = 0; private set
    var STRONG = 0; private set
    var SOFT = 0; private set
    var MUTED = 0; private set
    /** Quiet words on glass, where a bright page can shine through. */
    val QUIET get() = if (Glass.level == 0) MUTED else mix(MUTED, TEXT, if (Glass.level == 2) .54f else .44f)
    var NODE = 0; private set
    var CLOSED = 0; private set
    var ACCENT = 0; private set
    var ON_ACCENT = 0; private set
    var STAR_LIGHT = -1; private set
    var private = false; private set
    private var worn = Triple("Default", "", false)
    const val WARN = 0xFFF0B45A.toInt()
    const val DANGER = 0xFFFF8FA3.toInt()

    init { wear("Default", "", false) }

    fun blend(a: Int, b: Int, share: Float) = mix(a, b, share)
    private fun mix(a: Int, b: Int, share: Float) = android.graphics.Color.rgb(
        (Color.red(a) + (Color.red(b) - Color.red(a)) * share).toInt(), (Color.green(a) + (Color.green(b) - Color.green(a)) * share).toInt(), (Color.blue(a) + (Color.blue(b) - Color.blue(a)) * share).toInt())

    /** Puts a look on. False when it was on already. `accent`: a colour that goes before the theme's own. */
    fun wear(theme: String, accent: String, hidden: Boolean): Boolean {
        val before = listOf(BG, SURFACE, TEXT, ACCENT, private)
        worn = Triple(theme, accent, hidden)
        val t = if (hidden) null else THEMES[theme]
        private = hidden
        if (t == null) {
            BG = if (hidden) 0xFF02040A.toInt() else 0xFF000000.toInt(); SURFACE = 0xFF13161A.toInt(); TEXT = 0xFFE8ECEF.toInt(); STRONG = 0xFFF2F5F7.toInt(); SOFT = 0xFFAEB7BF.toInt(); MUTED = 0xFF7D868F.toInt(); NODE = 0xFF5B656F.toInt(); CLOSED = 0xFF6B757E.toInt(); STAR_LIGHT = -1
        } else {
            BG = t.bg; SURFACE = t.surface; TEXT = t.text; STRONG = mix(t.text, -1, .5f); SOFT = mix(t.text, t.bg, .25f); MUTED = mix(t.text, t.bg, .5f); NODE = mix(t.text, t.bg, .62f); CLOSED = mix(t.text, t.bg, .55f); STAR_LIGHT = t.star
        }
        ACCENT = if (hidden) 0xFFB6A8FF.toInt() else Prefs.ACCENTS[accent] ?: t?.accent ?: Prefs.ACCENTS.values.first()
        ON_ACCENT = if (t == null && !hidden && ACCENT == 0xFF5AD0F0.toInt()) 0xFF00131B.toInt() else if (Color.luminance(ACCENT) > .18f) 0xFF000000.toInt() else -1
        return before != listOf(BG, SURFACE, TEXT, ACCENT, private)
    }

    /** For what is drawn outside of the app: this look while `draw` runs, then the one that was on. */
    fun asif(theme: String, accent: String, draw: () -> Unit) {
        val was = worn
        wear(theme, accent, false)
        try { draw() } finally { wear(was.first, was.second, was.third) }
    }

    /** The accent, partly see-through. */
    fun accent(alpha: Int) = ACCENT and 0xFFFFFF or (alpha shl 24)

    const val HAIR = 0x0FFFFFFF

    const val STAR = "M12 2C12.8 8.5 15.5 11.2 22 12C15.5 12.8 12.8 15.5 12 22C11.2 15.5 8.5 12.8 2 12C8.5 11.2 11.2 8.5 12 2Z"
    const val CHAT = "M5 5h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8l-5 4v-4H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z"
    const val BACK = "M15 6l-6 6 6 6"
    const val FORWARD = "M9 6l6 6-6 6"
    const val RELOAD = "M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5"
    const val PLUS = "M12 5v14M5 12h14"
    const val CLOSE = "M6 6l12 12M18 6L6 18"
    const val UP = "M12 19V6m0 0l-5 5m5-5l5 5"
    const val DOWN = "M12 5v13m0 0l-5-5m5 5l5-5"
    const val SAVE = "M12 4v11m0 0l-4-4m4 4l4-4M5 19h14"
    const val SEND = "M4 12h15m0 0l-6-6m6 6l-6 6"
    const val SHARE = "M12 15V4m0 0L8 8m4-4l4 4M5 13v6h14v-6"
    const val FIND = "M20 20l-4.5-4.5M5 11a6 6 0 1 0 12 0a6 6 0 1 0-12 0"
    const val SHIELD = "M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z"
    const val LOCK = "M7 11h10a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2zM8 11V8a4 4 0 0 1 8 0v3"
    const val UNLOCKED = "M7 11h10a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2zM8 11V8a4 4 0 0 1 7.5-2"
    const val COPY = "M5 15V5h10M11 9h6a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-6a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z"
    const val MORE = "M6 12h.01M12 12h.01M18 12h.01"
    const val INFO = "M12 11v5M12 8h.01M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0"
    const val CLOCK = "M12 8v4l3 2M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0"

    const val MOON = "M20 14.5A8 8 0 1 1 9.5 4 6.5 6.5 0 0 0 20 14.5z"
    const val TUNE = "M4 7h9M17 7h3M4 17h3M11 17h9M13 7a2 2 0 1 0 4 0a2 2 0 1 0-4 0M7 17a2 2 0 1 0 4 0a2 2 0 1 0-4 0"
    const val BOOK = "M7 4h10v16l-5-4-5 4z"
    const val CAMERA = "M4 7h11v10H4zM15 11l5-3v8l-5-3"
    const val VOICE = "M9 6a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0zM6 11a6 6 0 0 0 12 0M12 17v4"
    const val BRANCH = "M7 4v10m0 0a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5zM17 5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5zM17 10a7 7 0 0 1-7 6"
    const val HALT = "M7 7h10v10H7z"
    const val HOME = "M7 3h10a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM12 8.500v6M9 11.500h6"
    const val PAGE = "M7 3h7l4 4v14H7zM10 11h5M10 14.5h5M10 18h3"
    const val KEY = "M14.5 9.5a4 4 0 1 0-3.4 3.95L13 15.4h2v2h2v2h3v-3l-5.9-5.9c.3-.3.4-.7.4-1zM9.5 9.5h.01"
    const val EYE = "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12zM9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0"
    const val SOUND = "M4 10v4h3l5 4V6L7 10zM16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11"
    const val MUTE = "M4 10v4h3l5 4V6L7 10zM16 10l4 4M20 10l-4 4"
    const val GLOBE = "M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0M4 12h16M12 4c2.5 2.5 3.5 5 3.5 8s-1 5.5-3.5 8c-2.5-2.5-3.5-5-3.5-8s1-5.5 3.5-8"
    const val PICTURE = "M5 5h14v14H5zM5 16l4-4 3 3 3-3 4 4M9 9h.01"
    const val PLAY = "M8.500 5.500v13l10.500-6.500z"
    const val PAUSE = "M9 6v12M15 6v12"
    const val NEXT = "M6 6v12l9-6zM18 6v12"
    const val PREVIOUS = "M18 6v12l-9-6zM6 6v12"
    const val BACK10 = "M12 6l-6 6 6 6M19 6l-6 6 6 6"
    const val ON10 = "M12 6l6 6-6 6M5 6l6 6-6 6"
    const val SUN = "M8 12a4 4 0 1 0 8 0a4 4 0 1 0-8 0M12 3v1.500M12 19.500V21M3 12h1.500M19.500 12H21M5.600 5.600l1.100 1.100M17.300 17.300l1.100 1.100M18.400 5.600l-1.100 1.100M6.700 17.300l-1.100 1.100"
    const val EARS = "M4 15v-3a8 8 0 0 1 16 0v3M4 14h3.500v5H6a2 2 0 0 1-2-2zM20 14h-3.500v5H18a2 2 0 0 0 2-2z"
    const val TURN = "M4 9V5h4M20 15v4h-4M4 5l5 5M20 19l-5-5M14 5h5v5M10 19H5v-5"
    const val MUSIC = "M9 17V6l10-2v11M4 17a2.500 2.500 0 1 0 5 0a2.500 2.500 0 1 0-5 0M14 15a2.500 2.500 0 1 0 5 0a2.500 2.500 0 1 0-5 0"
    const val VIDEO = "M4 6h16v12H4zM10 9.500v5l4.500-2.500z"
    const val SUBS = "M4 6h16v12H4zM10.500 10.800a1.800 1.800 0 1 0 0 2.400M17 10.800a1.800 1.800 0 1 0 0 2.400"
    const val PIN = "M9 4h6l-1 6 3 3H7l3-3zM12 13v7"
    const val WINDOW = "M4 6h16v12H4zM12 12h6v4h-6z"
    const val FILL = "M4 9V5h4M20 9V5h-4M4 15v4h4M20 15v4h-4"
    const val WIDE = "M4 6.500h16v11H4zM9.500 10l-2 2 2 2M14.500 10l2 2-2 2"
    const val AGAIN = "M7 7h9a3 3 0 0 1 3 3v1M17 17H8a3 3 0 0 1-3-3v-1M9 4.500L6.500 7 9 9.500M15 14.500l2.500 2.500-2.500 2.500"
    const val LIST = "M4 6h3v3H4zM4 15h3v3H4zM11 7.500h9M11 16.500h9"
    const val GRID = "M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z"
    const val MINUS = "M5 12h14"
    const val TICK = "M5 12.500l4.500 4.500L19 7.500"
    const val SCREEN = "M4 5h16v11H4zM9 20h6M12 16v4"
    const val LAPTOP = "M6 5h12a1 1 0 0 1 1 1v9H5V6a1 1 0 0 1 1-1zM3 18.5h18"
    const val PUZZLE = "M9 5a2 2 0 1 1 4 0h5v5a2 2 0 1 1 0 4v5h-5a2 2 0 1 0-4 0H4v-5a2 2 0 1 0 0-4V5z"
    const val TRASH = "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13"
    const val HAND = "M12 21c-4 0-6-3-7-7l-1-3 2-.5 2 3V5.500a1.300 1.300 0 0 1 2.600 0V11M10.600 11V4.500a1.300 1.300 0 0 1 2.600 0V11M13.200 11V5.500a1.300 1.300 0 0 1 2.600 0V12M15.800 12V8a1.300 1.300 0 0 1 2.600 0v6c0 4-2.400 7-6.400 7"
    const val FINGER = "M7 19c1-2 1.500-4 1.500-7a3.500 3.500 0 0 1 7 0c0 3-.3 5.500-1.200 8M12 12c0 4-.6 6.500-2 9M5 16.500c.4-1.300.5-2.800.5-4.500a6.500 6.500 0 0 1 11-4.700M18.400 10c.2.700.2 1.300.2 2 0 2.500-.2 4.500-.7 6.500M7 5.300A9 9 0 0 1 17 5"
    const val CHECK = "M5 5h14v14H5zM8.5 12l2.500 2.500 4.500-5"
    const val HEAD = "M6 5v14M18 5v14M6 12h12"
    const val BOLD = "M8 5h5a3.500 3.500 0 0 1 0 7H8zM8 12h6a3.500 3.500 0 0 1 0 7H8z"
    const val SLANT = "M10 5h7M7 19h7M14 5l-4 14"
    const val QUOTE = "M6 5v14M11 8h8M11 12h8M11 16h5"
    const val LINK = "M10 14a4 4 0 0 0 5.700 0l3-3a4 4 0 0 0-5.700-5.700l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3a4 4 0 0 0 5.700 5.700l1-1"
    const val UNDO = "M8 5L4 9l4 4M4 9h10a5 5 0 0 1 0 10h-3"
    const val REDO = "M16 5l4 4-4 4M20 9H10a5 5 0 0 0 0 10h3"
    const val PEN = "M5 19l1-4L16 5l3 3L9 18zM14 7l3 3"
    const val PRINT = "M7 9V4h10v5M7 17H4V9h16v8h-3M7 14h10v6H7z"

    private val fonts = HashMap<Int, Typeface>()
    fun font(c: Context, weight: Int): Typeface = fonts.getOrPut(weight) {
        c.resources.getFont(when (weight) { 700 -> R.font.familjen_700; 600 -> R.font.familjen_600; 500 -> R.font.familjen_500; else -> R.font.familjen_400 })
    }
}

fun Context.dp(v: Float): Float = v * resources.displayMetrics.density
fun Context.dp(v: Int): Int = Math.round(v * resources.displayMetrics.density)
fun View.dp(v: Float): Float = context.dp(v)
fun View.dp(v: Int): Int = context.dp(v)

/** A shape from the 24-unit icon grid, drawn as a line or filled. */
class Icon(c: Context, path: String, size: Int, private val color: Int, width: Float = 1.6f, private val filled: Boolean = false) : Drawable() {
    private val px = c.dp(size)
    private val shape = Path(PathParser.createPathFromPathData(path))
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = this@Icon.color
        style = if (filled) Paint.Style.FILL else Paint.Style.STROKE
        strokeWidth = if (path == Look.MORE) 2.6f else width
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }

    override fun draw(canvas: Canvas) {
        val s = canvas.save()
        canvas.translate(bounds.left.toFloat(), bounds.top.toFloat())
        canvas.scale(bounds.width() / 24f, bounds.height() / 24f)
        canvas.drawPath(shape, paint)
        canvas.restoreToCount(s)
    }

    override fun getIntrinsicWidth() = px
    override fun getIntrinsicHeight() = px
    override fun setAlpha(alpha: Int) { paint.alpha = alpha }
    override fun setColorFilter(f: ColorFilter?) { paint.colorFilter = f }
    @Deprecated("Deprecated in Java") override fun getOpacity() = PixelFormat.TRANSLUCENT
}

fun Context.star(size: Int, color: Int = Look.ACCENT) = Icon(this, Look.STAR, size, color, filled = true)

fun round(color: Int, radius: Float) = GradientDrawable().apply { setColor(color); cornerRadius = radius }
fun Context.press(content: Drawable?, radius: Float) = RippleDrawable(android.content.res.ColorStateList.valueOf(0x1AFFFFFF), content, round(-1, radius))

fun Context.text(words: CharSequence, size: Float = 15f, color: Int = Look.TEXT, weight: Int = 400, oneLine: Boolean = true) = TextView(this).apply {
    text = words
    textSize = size
    setTextColor(color)
    typeface = Look.font(context, weight)
    includeFontPadding = false
    gravity = Gravity.CENTER_VERTICAL
    if (oneLine) { maxLines = 1; isSingleLine = true; ellipsize = TextUtils.TruncateAt.END } else setLineSpacing(0f, 1.25f)
}

/** A round button of 48 points with a name for screen readers. */
fun Context.button(name: String, icon: Drawable, act: () -> Unit) = ImageView(this).apply {
    contentDescription = name
    setImageDrawable(icon)
    scaleType = ImageView.ScaleType.CENTER
    background = press(null, dp(24f))
    setOnClickListener { act() }
}

/** The scroll bar of our own pages: slim, in the page's own colours, gone when nothing moves (F3). */
fun android.widget.ScrollView.slimBar() {
    isVerticalScrollBarEnabled = true
    isScrollbarFadingEnabled = true
    scrollBarStyle = View.SCROLLBARS_INSIDE_OVERLAY
    scrollBarSize = dp(4)
    verticalScrollbarThumbDrawable = android.graphics.drawable.InsetDrawable(round(Look.SOFT and 0x00FFFFFF or 0x59000000, dp(2f)), 0, 0, dp(1), 0)
}
