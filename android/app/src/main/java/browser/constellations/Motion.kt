package browser.constellations

import android.animation.ValueAnimator
import android.view.Choreographer
import android.view.View
import android.view.animation.PathInterpolator
import kotlin.math.abs
import kotlin.math.sqrt

/** Every time and curve of the app's movement (D-024). The curves are those of `ui/tokens.css`. */
object Motion {
    const val QUICK = 120L
    const val CALM = 200L
    val OUT = PathInterpolator(.2f, .8f, .2f, 1f)
    val IN_OUT = PathInterpolator(.4f, 0f, .2f, 1f)
    /** How firmly things that a finger has let go of run to their place. */
    const val FIRM = 700f
    /** False when the phone is set to show no animations. */
    val on get() = ValueAnimator.areAnimatorsEnabled()
    /** False where things only fade (Glass.look). */
    val swings get() = on && Glass.springs
}

/**
 * Runs to a place at the speed it has, or the finger had; so it can be turned round half way. `step` gets the place, in pixels.
 * `ratio` 1: without swinging past it. Under 1: with one small swing.
 */
class Spring(private val firm: Float = Motion.FIRM, private val ratio: Float = 1f, private val step: (Float) -> Unit) : Choreographer.FrameCallback {
    var at = 0f
        private set
    private var to = 0f
    private var speed = 0f
    private var last = 0L
    private var then: (() -> Unit)? = null
    var isRunning = false
        private set

    /** Puts it there at once, as under a finger. */
    fun put(x: Float) { halt(); at = x; step(x) }

    fun run(target: Float, velocity: Float = if (isRunning) speed else 0f, done: () -> Unit = {}) {
        halt()
        to = target; speed = velocity; then = done
        if (!Motion.on || (abs(to - at) < .5f && abs(speed) < 20f)) { end(); return }
        isRunning = true
        last = 0L
        Choreographer.getInstance().postFrameCallback(this)
    }

    /** To the end of what is running, now. */
    fun finish() { if (isRunning) { halt(); end() } }

    private fun halt() { isRunning = false; Choreographer.getInstance().removeFrameCallback(this) }
    private fun end() { at = to; step(at); val t = then; then = null; t?.invoke() }

    override fun doFrame(now: Long) {
        if (!isRunning) return
        // The first frame moves too: the finger has only just left.
        var left = if (last == 0L) .008f else ((now - last) / 1e9f).coerceIn(0f, .048f)
        last = now
        val damp = 2 * ratio * sqrt(firm)
        while (left > 0f) {
            val dt = left.coerceAtMost(.002f)
            speed += (-firm * (at - to) - damp * speed) * dt
            at += speed * dt
            left -= dt
        }
        if (abs(to - at) < 2f && abs(speed) < 150f) { isRunning = false; end(); return }
        step(at)
        Choreographer.getInstance().postFrameCallback(this)
    }
}

private val swings = java.util.WeakHashMap<View, Swing>()
/** How far something is there: 1000 is all. It holds its view weakly, or it would never be let go of. */
private class Swing(v: View) {
    private val view = java.lang.ref.WeakReference(v)
    var shift = 0f
    val spring: Spring = Spring(420f, .72f) { s -> view.get()?.run { alpha = (s / 600).coerceIn(0f, 1f); translationY = shift * (1 - s / 1000) } }
}

/** A new finger on something that is going away: it isn't for it any more but for what lies under it. */
fun finds(there: Boolean, e: android.view.MotionEvent) = there || e.actionMasked != android.view.MotionEvent.ACTION_DOWN

/** Comes or goes. `shift`: from how far below. Asking twice for the same changes nothing. */
fun View.appear(on: Boolean, shift: Float = 0f) {
    if (on == (tag == true) && tag != null) return
    tag = on
    animate().cancel()
    if (shift != 0f && Motion.swings) {
        val s = swings.getOrPut(this) { Swing(this).apply { spring.put(if (visibility == View.VISIBLE) 1000f else 0f) } }
        if (on && visibility != View.VISIBLE) { s.spring.put(0f); visibility = View.VISIBLE }
        s.shift = shift
        s.spring.run(if (on) 1000f else 0f) { if (!on) visibility = View.INVISIBLE }
        return
    }
    swings.remove(this)?.spring?.finish()
    if (on) {
        if (visibility != View.VISIBLE) { alpha = 0f; translationY = shift; visibility = View.VISIBLE }
        animate().alpha(1f).translationY(0f).setInterpolator(Motion.OUT).setDuration(Motion.CALM).withEndAction(null).start()
    } else animate().alpha(0f).translationY(shift).setInterpolator(Motion.IN_OUT).setDuration(Motion.QUICK).withEndAction { visibility = View.INVISIBLE }.start()
}
