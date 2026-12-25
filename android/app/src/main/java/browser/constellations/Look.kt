package browser.constellations

import android.content.Context
import android.graphics.Canvas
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
    const val BG = 0xFF000000.toInt()
    const val SURFACE = 0xFF13161A.toInt()
    const val TEXT = 0xFFE8ECEF.toInt()
    const val STRONG = 0xFFF2F5F7.toInt()
    const val SOFT = 0xFFAEB7BF.toInt()
    const val MUTED = 0xFF7D868F.toInt()
    const val NODE = 0xFF5B656F.toInt()
    const val CLOSED = 0xFF6B757E.toInt()
    const val ACCENT = 0xFF5AD0F0.toInt()
    const val ON_ACCENT = 0xFF00131B.toInt()
    const val WARN = 0xFFF0B45A.toInt()
    const val HAIR = 0x0FFFFFFF
    const val QUIET = 220L

    const val STAR = "M12 2C12.8 8.5 15.5 11.2 22 12C15.5 12.8 12.8 15.5 12 22C11.2 15.5 8.5 12.8 2 12C8.5 11.2 11.2 8.5 12 2Z"
    const val BACK = "M15 6l-6 6 6 6"
    const val FORWARD = "M9 6l6 6-6 6"
    const val RELOAD = "M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5"
    const val PLUS = "M12 5v14M5 12h14"
    const val CLOSE = "M6 6l12 12M18 6L6 18"
    const val UP = "M12 19V6m0 0l-5 5m5-5l5 5"
    const val DOWN = "M12 5v13m0 0l-5-5m5 5l5-5"
    const val SAVE = "M12 4v11m0 0l-4-4m4 4l4-4M5 19h14"
    const val SHARE = "M12 15V4m0 0L8 8m4-4l4 4M5 13v6h14v-6"
    const val FIND = "M20 20l-4.5-4.5M5 11a6 6 0 1 0 12 0a6 6 0 1 0-12 0"
    const val SHIELD = "M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z"
    const val LOCK = "M7 11h10a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2zM8 11V8a4 4 0 0 1 8 0v3"
    const val UNLOCKED = "M7 11h10a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2zM8 11V8a4 4 0 0 1 7.5-2"
    const val COPY = "M5 15V5h10M11 9h6a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-6a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z"
    const val MORE = "M6 12h.01M12 12h.01M18 12h.01"
    const val INFO = "M12 11v5M12 8h.01M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0"
    const val CLOCK = "M12 8v4l3 2M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0"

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

fun View.appear(on: Boolean, shift: Float = 0f) {
    if (on == (tag == true) && tag != null) return
    tag = on
    animate().cancel()
    if (on) { visibility = View.VISIBLE; animate().alpha(1f).translationY(0f).setDuration(Look.QUIET).withEndAction(null).start() } else {
        animate().alpha(0f).translationY(shift).setDuration(Look.QUIET).withEndAction { visibility = View.INVISIBLE }.start()
    }
}
