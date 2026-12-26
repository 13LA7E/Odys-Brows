package browser.constellations

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.ImageFormat
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.SurfaceTexture
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.widget.FrameLayout
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.LuminanceSource
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import kotlin.math.max

/** The camera, looking for a code. Pictures are looked at here and kept nowhere. */
@SuppressLint("ViewConstructor")
class Scan(c: Context, private val found: (String) -> Unit, private val failed: () -> Unit) : FrameLayout(c), TextureView.SurfaceTextureListener {
    private val picture = TextureView(c).also { it.surfaceTextureListener = this; addView(it, -1, -1) }
    private var thread: HandlerThread? = null
    private var camera: CameraDevice? = null
    private var reader: ImageReader? = null
    private var done = false
    private var size = android.util.Size(1280, 720)

    init {
        clipToOutline = true; background = round(Look.SURFACE, dp(20f)); contentDescription = "Camera, looking for the code"
        // The corners of the drawing: here belongs the code.
        addView(object : View(c) {
            private val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Look.ACCENT; style = Paint.Style.STROKE; strokeWidth = dp(3f); strokeCap = Paint.Cap.ROUND }
            private val e = dp(36f); private val r = dp(18f)
            private val round = RectF(e, e, e + 2 * r, e + 2 * r)
            override fun onDraw(c: Canvas) {
                val l = dp(16f); val w = width.toFloat(); val h = height.toFloat()
                for (i in 0..3) {
                    c.save(); c.scale(if (i % 2 == 0) 1f else -1f, if (i < 2) 1f else -1f, w / 2, h / 2)
                    c.drawArc(round, 180f, 90f, false, p); c.drawLine(e + r, e, e + r + l, e, p); c.drawLine(e, e + r, e, e + r + l, p); c.restore()
                }
            }
        }, -1, -1)
    }

    override fun onSurfaceTextureAvailable(s: SurfaceTexture, w: Int, h: Int) { fit(); open(s) }
    override fun onSurfaceTextureSizeChanged(s: SurfaceTexture, w: Int, h: Int) = fit()
    override fun onSurfaceTextureUpdated(s: SurfaceTexture) = Unit
    override fun onSurfaceTextureDestroyed(s: SurfaceTexture): Boolean { close(); return true }

    /** The camera's picture lies on its side; it is turned the way the phone is held and fills the square. */
    private fun fit() {
        val w = picture.width.toFloat(); val h = picture.height.toFloat()
        if (w == 0f || h == 0f) return
        val turn = when (display?.rotation) { Surface.ROTATION_90 -> 270f; Surface.ROTATION_270 -> 90f; Surface.ROTATION_180 -> 180f; else -> 0f }
        val upright = turn % 180 == 0f
        // As the view shows it by itself, the picture is squeezed into it: undone, then enlarged to fill.
        val a = size.height.toFloat(); val b = size.width.toFloat() // its width and height when the phone is upright
        val s = if (upright) max(w / a, h / b) else max(w / b, h / a)
        picture.setTransform(Matrix().apply { setScale(a * s / w, b * s / h, w / 2, h / 2); postRotate(turn, w / 2, h / 2) })
    }

    @SuppressLint("MissingPermission") // asked for before this view is made
    private fun open(s: SurfaceTexture) {
        try {
            val m = context.getSystemService(CameraManager::class.java)
            val id = m.cameraIdList.firstOrNull { m.getCameraCharacteristics(it).get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_BACK } ?: m.cameraIdList.first()
            val sizes = m.getCameraCharacteristics(id).get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)!!.getOutputSizes(ImageFormat.YUV_420_888)
            size = sizes.filter { it.width <= 1600 && it.width >= it.height }.maxByOrNull { it.width * it.height } ?: sizes.last()
            fit()
            s.setDefaultBufferSize(size.width, size.height)
            val t = HandlerThread("scan").apply { start() }; thread = t
            val on = Handler(t.looper)
            val r = ImageReader.newInstance(size.width, size.height, ImageFormat.YUV_420_888, 2); reader = r
            var last = 0L
            r.setOnImageAvailableListener({ i ->
                val image = i.acquireLatestImage() ?: return@setOnImageAvailableListener
                val text = image.use {
                    val now = System.currentTimeMillis()
                    if (done || now - last < 120) null else {
                        last = now
                        val y = it.planes[0]
                        val b = ByteArray(y.buffer.remaining()).also(y.buffer::get)
                        read(PlanarYUVLuminanceSource(b, y.rowStride, b.size / y.rowStride, 0, 0, minOf(it.width, y.rowStride), minOf(it.height, b.size / y.rowStride), false))
                    }
                } ?: return@setOnImageAvailableListener
                post { if (!done && isAttachedToWindow) { done = true; close(); found(text) } }
            }, on)
            m.openCamera(id, object : CameraDevice.StateCallback() {
                override fun onOpened(c: CameraDevice) {
                    if (thread == null) { c.close(); return }
                    camera = c
                    val show = Surface(s)
                    runCatching {
                        c.createCaptureSession(SessionConfiguration(SessionConfiguration.SESSION_REGULAR, listOf(OutputConfiguration(show), OutputConfiguration(r.surface)), { on.post(it) }, object : CameraCaptureSession.StateCallback() {
                            override fun onConfigured(x: CameraCaptureSession) {
                                runCatching { x.setRepeatingRequest(c.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply { addTarget(show); addTarget(r.surface); set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE) }.build(), null, on) }
                            }
                            override fun onConfigureFailed(x: CameraCaptureSession) { post(failed) }
                        }))
                    }.onFailure { post(failed) }
                }
                override fun onDisconnected(c: CameraDevice) = c.close()
                override fun onError(c: CameraDevice, why: Int) { c.close(); post(failed) }
            }, on)
        } catch (_: Exception) { close(); post(failed) }
    }

    fun close() { runCatching { camera?.close() }; camera = null; runCatching { reader?.close() }; reader = null; thread?.quitSafely(); thread = null }
    override fun onDetachedFromWindow() { close(); super.onDetachedFromWindow() }

    companion object {
        fun read(s: LuminanceSource): String? = runCatching { QRCodeReader().decode(BinaryBitmap(HybridBinarizer(s)), mapOf(DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE), DecodeHintType.TRY_HARDER to true)).text }.getOrNull()
    }
}
