package browser.constellations

import android.annotation.SuppressLint
import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.text.TextPaint
import android.text.TextUtils
import android.view.View

/** What stands where the page will be until the page itself is drawn: its last picture, or its name. Takes no touches. */
@SuppressLint("ViewConstructor")
class Stage(c: Context) : View(c) {
    /** Where the page is. */
    val page = RectF()
    private var below: Bitmap? = null
    private var above: Bitmap? = null
    private var name: String? = null
    private var named = false
    private var site = ""
    private var share = 1f
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private val black = Paint().apply { color = Look.BG }
    private val words = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER }
    private val star = c.star(26)
    private val shape = Path()
    private val place = RectF()
    private var run: ValueAnimator? = null

    init { visibility = INVISIBLE; importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }

    fun corners(radius: Float) {
        shape.reset()
        shape.addRoundRect(page, FloatArray(8) { radius }, Path.Direction.CW)
        invalidate()
    }

    private fun set(from: Bitmap?, tab: Tab?) {
        run?.cancel(); animate().cancel()
        below = from; above = tab?.picture; name = tab?.name; site = tab?.let { Address.site(it.url) } ?: ""
        alpha = 1f; translationX = 0f; share = 1f; named = false
        visibility = VISIBLE
        invalidate()
    }

    /** The page of `tab` as a whole, to be slid in: with its name, when there is no picture of it. */
    fun hold(tab: Tab) { set(null, tab); named = true }

    /** From what was there (`from`, or what lies below this view when there is none) to the page of `tab`. */
    fun change(from: Bitmap?, tab: Tab, done: () -> Unit) {
        set(from, tab)
        if (!Motion.on) { done(); return }
        share = 0f
        run = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = Motion.CALM; interpolator = Motion.OUT
            addUpdateListener { share = it.animatedValue as Float; invalidate(); if (it.animatedFraction >= 1f) done() }
            start()
        }
    }

    /** From an old picture to what lies below. */
    fun leave(from: Bitmap) { set(from, null); lift(Motion.CALM) }

    fun lift(time: Long = Motion.QUICK) {
        if (visibility != VISIBLE) return
        run?.cancel(); share = 1f
        animate().alpha(0f).setDuration(time).setInterpolator(Motion.IN_OUT).withEndAction(::away).start()
    }

    fun away() { run?.cancel(); animate().cancel(); visibility = INVISIBLE; below = null; above = null; name = null }

    override fun onDraw(canvas: Canvas) {
        val s = canvas.save()
        canvas.clipPath(shape)
        below?.let { canvas.drawRect(page, black); picture(canvas, it, 1f, 1f) }
        if (name != null) {
            black.alpha = (share * 255).toInt()
            canvas.drawRect(page, black)
            black.alpha = 255
            val big = .97f + .03f * share
            val old = above
            if (old != null) picture(canvas, old, share, big) else if (named) label(canvas, share)
        }
        canvas.restoreToCount(s)
    }

    private fun picture(canvas: Canvas, b: Bitmap, light: Float, big: Float) {
        paint.alpha = (light * 255).toInt()
        val w = page.width() * big
        val x = page.centerX() - w / 2
        val y = page.top + page.height() * (1 - big) / 2
        place.set(x, y, x + w, y + w * b.height / b.width)
        canvas.drawBitmap(b, null, place, paint)
    }

    private fun label(canvas: Canvas, light: Float) {
        val x = page.centerX(); val y = page.top + page.height() * .4f; val r = star.intrinsicWidth / 2
        val a = (light * 255).toInt()
        star.alpha = a
        star.setBounds((x - r).toInt(), (y - r).toInt(), (x + r).toInt(), (y + r).toInt()); star.draw(canvas)
        val size = resources.displayMetrics.scaledDensity()
        words.typeface = Look.font(context, 500); words.textSize = 16 * size; words.color = Look.TEXT; words.alpha = a
        val first = name ?: ""
        canvas.drawText(TextUtils.ellipsize(first, words, page.width() * .76f, TextUtils.TruncateAt.END).toString(), x, y + dp(46f), words)
        if (site.isNotEmpty() && site != first) {
            words.typeface = Look.font(context, 400); words.textSize = 13 * size; words.color = Look.MUTED; words.alpha = a
            canvas.drawText(TextUtils.ellipsize(site, words, page.width() * .76f, TextUtils.TruncateAt.END).toString(), x, y + dp(70f), words)
        }
    }

    private fun android.util.DisplayMetrics.scaledDensity() = android.util.TypedValue.applyDimension(android.util.TypedValue.COMPLEX_UNIT_SP, 1f, this)
}
