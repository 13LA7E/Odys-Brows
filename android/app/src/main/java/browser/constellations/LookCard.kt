package browser.constellations

import android.animation.ArgbEvaluator
import android.annotation.SuppressLint
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.view.View
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.Random

/** The new tab and the bar in small, above the settings that change them (H7). A change runs over into the next look; nothing moves by itself. */
@SuppressLint("ViewConstructor")
class LookCard(ui: MainActivity) : View(ui) {
    /** Colours, then shares of what is there. */
    private class State(val colours: IntArray, val shares: FloatArray)
    private val goal = State(
        intArrayOf(Look.BG, Look.blend(Look.BG, Glass.body(), if (Glass.level == 2) .55f else if (Glass.level == 1) .78f else 1f), Look.STRONG, Look.MUTED, Look.ACCENT, Look.STAR_LIGHT),
        floatArrayOf(if (Prefs.stars == "Off") 0f else 1f, if (Prefs.showClock) 1f else 0f, if (Prefs.showGreeting) 1f else 0f, Prefs.wallpaperDim / 100f, if (Glass.level > 0) 1f else 0f))
    private val from = last ?: goal
    private var way = 1f
    private val spring = Spring { way = it / 100f; invalidate() }
    private val picture = Wallpaper.load(ui)?.let { b -> val s = 480f / maxOf(b.width, b.height); if (s < 1) android.graphics.Bitmap.createScaledBitmap(b, (b.width * s).toInt().coerceAtLeast(1), (b.height * s).toInt().coerceAtLeast(1), true) else b }
    private val stars = Random(7).let { r -> List(44) { floatArrayOf(r.nextFloat(), r.nextFloat(), .5f + r.nextFloat() * .7f, .3f + r.nextFloat() * .5f) } }
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER }
    private val card = Path()
    private val box = RectF()
    private val star = androidx.core.graphics.PathParser.createPathFromPathData(Look.STAR)
    private val now = Calendar.getInstance()
    private val hello get() = when (now.get(Calendar.HOUR_OF_DAY)) { in 5..11 -> "Good morning"; in 12..17 -> "Good afternoon"; else -> "Good evening" } + if (Prefs.greetingName.isBlank()) "" else ", ${Prefs.greetingName.trim()}"
    private val time = SimpleDateFormat(if (Prefs.clock == "12-hour" || Prefs.clock == "As the phone" && !android.text.format.DateFormat.is24HourFormat(ui)) "h:mm" else "H:mm", Locale.ENGLISH).format(Date())
    private val day = SimpleDateFormat("EEEE d MMMM", Locale.ENGLISH).format(Date())

    init { contentDescription = "How it looks with these settings"; last = goal }
    override fun onAttachedToWindow() { super.onAttachedToWindow(); if (from !== goal) { spring.put(0f); spring.run(100f) } }
    override fun onDetachedFromWindow() { super.onDetachedFromWindow(); spring.finish() }

    private fun colour(i: Int) = MIX.evaluate(way.coerceIn(0f, 1f), from.colours[i], goal.colours[i]) as Int
    private fun share(i: Int) = (from.shares[i] + (goal.shares[i] - from.shares[i]) * way).coerceIn(0f, 1f)
    private fun Canvas.say(s: String, size: Float, y: Float, colour: Int, share: Float, weight: Int = 400) {
        if (share <= 0f) return
        line.typeface = Look.font(context, weight); line.textSize = dp(size); line.color = colour; line.alpha = (255 * share).toInt()
        drawText(s, width / 2f, y, line)
    }

    override fun onDraw(c: Canvas) {
        val w = width.toFloat(); val h = height.toFloat()
        box.set(0f, 0f, w, h); card.rewind(); card.addRoundRect(box, dp(16f), dp(16f), Path.Direction.CW)
        c.save(); c.clipPath(card)
        c.drawColor(colour(0))
        if (picture != null) {
            val s = maxOf(w / picture.width, h / picture.height)
            box.set((w - picture.width * s) / 2, (h - picture.height * s) / 2, (w + picture.width * s) / 2, (h + picture.height * s) / 2)
            paint.alpha = 255; c.drawBitmap(picture, null, box, paint)
            c.drawColor((share(3) * 255).toInt() shl 24)
        } else for (s in stars) { paint.color = colour(5); paint.alpha = (s[3] * share(0) * 255).toInt(); c.drawCircle(s[0] * w, s[1] * h, dp(s[2]), paint) }
        val clock = share(1); val greet = share(2)
        c.say(hello, 12f, h * .42f - dp(26f) * clock, colour(3), greet)
        c.say(time, 34f, h * .46f + dp(6f) * greet, colour(2), clock, 500)
        c.say(day, 11f, h * .46f + dp(22f) + dp(6f) * greet, colour(3), clock)
        // The bar, with the star of the trail in the accent.
        val x = w / 2 - dp(112f); val y = h - dp(44f); val r = dp(16f)
        box.set(x, y, w - x, y + 2 * r)
        paint.color = colour(1); c.drawRoundRect(box, r, r, paint)
        paint.style = Paint.Style.STROKE; paint.strokeWidth = dp(1f); paint.color = -1; paint.alpha = (18 + 20 * share(4)).toInt(); c.drawRoundRect(box, r, r, paint); paint.style = Paint.Style.FILL
        paint.color = colour(3); box.set(x + dp(40f), y + r - dp(2f), x + dp(128f), y + r + dp(2f)); c.drawRoundRect(box, dp(2f), dp(2f), paint)
        paint.color = colour(4); c.save(); c.translate(x + dp(13f), y + dp(9f)); c.scale(dp(14f) / 24, dp(14f) / 24); c.drawPath(star, paint); c.restore()
        c.restore()
        card.rewind(); box.set(0f, 0f, w, h); paint.style = Paint.Style.STROKE; paint.strokeWidth = dp(1f); paint.color = 0x24FFFFFF; c.drawRoundRect(box.apply { inset(dp(.5f), dp(.5f)) }, dp(16f), dp(16f), paint); paint.style = Paint.Style.FILL
    }

    companion object { private var last: State? = null; private val MIX = ArgbEvaluator() }
}
