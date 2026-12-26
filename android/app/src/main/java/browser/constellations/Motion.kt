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
}

/** Runs to a place at the speed the finger had, without swinging past it. `step` gets the place, in pixels. */
class Spring(private val step: (Float) -> Unit) : Choreographer.FrameCallback {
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

    fun run(target: Float, velocity: Float = 0f, done: () -> Unit = {}) {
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
        val damp = 2 * sqrt(Motion.FIRM)
        while (left > 0f) {
            val dt = left.coerceAtMost(.002f)
            speed += (-Motion.FIRM * (at - to) - damp * speed) * dt
            at += speed * dt
            left -= dt
        }
        if (abs(to - at) < 2f && abs(speed) < 150f) { isRunning = false; end(); return }
        step(at)
        Choreographer.getInstance().postFrameCallback(this)
    }
}

/** Comes or goes. `shift`: from how far below. Asking twice for the same changes nothing. */
fun View.appear(on: Boolean, shift: Float = 0f) {
    if (on == (tag == true) && tag != null) return
    tag = on
    animate().cancel()
    if (on) {
        if (visibility != View.VISIBLE) { alpha = 0f; translationY = shift; visibility = View.VISIBLE }
        animate().alpha(1f).translationY(0f).setInterpolator(Motion.OUT).setDuration(Motion.CALM).withEndAction(null).start()
    } else animate().alpha(0f).translationY(shift).setInterpolator(Motion.IN_OUT).setDuration(Motion.QUICK).withEndAction { visibility = View.INVISIBLE }.start()
}
