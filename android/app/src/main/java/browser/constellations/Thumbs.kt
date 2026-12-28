package browser.constellations

import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.os.Handler
import android.os.Looper
import android.util.LruCache
import android.util.Size
import android.widget.ImageView
import java.util.concurrent.Executors

/** Small pictures of files, made by Android outside our app. A file that is reported as harmful is not looked into. */
object Thumbs {
    private val kept = object : LruCache<String, Bitmap>(16 * 1024) { override fun sizeOf(k: String, b: Bitmap) = b.byteCount / 1024 }
    private val none = HashSet<String>()
    private val work = Executors.newFixedThreadPool(2)
    private val main = Handler(Looper.getMainLooper())

    private fun <T> read(c: Context, j: Downloads.Job, get: (MediaMetadataRetriever) -> T?): T? { val r = MediaMetadataRetriever(); return try { r.setDataSource(c, j.file); get(r) } catch (_: Exception) { null } finally { r.release() } }

    private fun make(c: Context, j: Downloads.Job, side: Int): Bitmap? = when (Files.group(j.name, j.type)) {
        "Pictures", "Videos" -> runCatching {
            val f = j.file!!
            if (f.scheme != "file") c.contentResolver.loadThumbnail(f, Size(side, side), null)
            else java.io.File(f.path!!).let { if (Files.group(j.name, j.type) == "Videos") android.media.ThumbnailUtils.createVideoThumbnail(it, Size(side, side), null) else android.media.ThumbnailUtils.createImageThumbnail(it, Size(side, side), null) }
        }.getOrNull()
        "Music" -> read(c, j) { it.embeddedPicture }?.let { b -> runCatching { android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(java.nio.ByteBuffer.wrap(b))) { d, i, _ -> val s = side / maxOf(i.size.width, i.size.height).toFloat(); if (s < 1) d.setTargetSize((i.size.width * s).toInt().coerceAtLeast(1), (i.size.height * s).toInt().coerceAtLeast(1)); d.allocator = android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE } }.getOrNull() }
        else -> null
    }

    /** Puts the picture of a file into a view once it is there. `then`: when something was found out about it. */
    fun put(v: ImageView, j: Downloads.Job, side: Int = 384, then: () -> Unit = {}) {
        if (j.harmful || j.file == null || j.state != Downloads.State.DONE) return
        val key = "${j.id} ${j.file} ${j.type} $side"
        v.setTag(R.id.thumb, key)
        fun show(b: Bitmap) { v.setImageDrawable(android.graphics.drawable.BitmapDrawable(v.resources, b)); v.scaleType = ImageView.ScaleType.CENTER_CROP }
        kept[key]?.let { show(it); then(); return }
        if (key in none) return
        val c = v.context.applicationContext
        work.execute {
            if (j.length == 0L && Files.group(j.name, j.type) in setOf("Videos", "Music")) j.length = read(c, j) { it.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() } ?: 0
            val b = make(c, j, side)
            main.post { if (b == null) none += key else kept.put(key, b); if (v.getTag(R.id.thumb) == key) { b?.let(::show); then() } }
        }
    }

    fun forget() = kept.evictAll()

    /** What is on the cover of a sound. */
    fun cover(c: Context, j: Downloads.Job, then: (Bitmap?) -> Unit) { if (j.harmful || j.file == null) then(null) else work.execute { val b = make(c, j, 720); main.post { then(b) } } }
}
