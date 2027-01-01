package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.view.MotionEvent
import android.view.ViewConfiguration
import org.mozilla.geckoview.GeckoView
import org.mozilla.geckoview.PanZoomController
import kotlin.math.abs

/** The page. Pulled down at its top, it asks to be loaded again. */
@SuppressLint("ViewConstructor")
class Web(c: Context, private val pulled: (down: Float, over: Boolean) -> Unit) : GeckoView(c) {
    private val slop = ViewConfiguration.get(c).scaledTouchSlop
    private var x0 = 0f
    private var y0 = 0f
    private var may = false
    private var pulling = false
    private var touch = 0
    /** A finger has been on this page since it came. */
    var used = false
    /** A finger has left the page: it may look different now. */
    var left: () -> Unit = {}

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                x0 = e.rawX; y0 = e.rawY; may = false; pulling = false; used = true
                val mine = ++touch
                // The page says whether it stands at its top and doesn't want the touch for itself.
                onTouchEventForDetailResult(e).accept { r ->
                    if (mine == touch && r != null) may = r.handledResult() != PanZoomController.INPUT_RESULT_HANDLED_CONTENT &&
                        r.scrollableDirections() and PanZoomController.SCROLLABLE_FLAG_TOP == 0 && r.overscrollDirections() and PanZoomController.OVERSCROLL_FLAG_VERTICAL != 0
                }
                return true
            }
            MotionEvent.ACTION_POINTER_DOWN -> may = false
            MotionEvent.ACTION_MOVE -> {
                val down = e.rawY - y0
                if (pulling) { pulled(down.coerceAtLeast(0f), false); return true }
                if (may && (down < -slop || abs(e.rawX - x0) > slop)) may = false // some other way first
                if (may && down > slop && !shouldPinOnScreen()) {
                    pulling = true; y0 = e.rawY
                    val stop = MotionEvent.obtain(e); stop.action = MotionEvent.ACTION_CANCEL; super.onTouchEvent(stop); stop.recycle()
                    return true
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                touch++; left()
                if (pulling) { pulling = false; pulled(if (e.actionMasked == MotionEvent.ACTION_UP) (e.rawY - y0).coerceAtLeast(0f) else 0f, true); return true }
            }
        }
        return if (pulling) true else super.onTouchEvent(e)
    }
}
