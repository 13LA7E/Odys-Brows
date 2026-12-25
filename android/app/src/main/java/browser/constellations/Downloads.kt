package browser.constellations

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import org.mozilla.geckoview.WebResponse
import java.util.concurrent.Executors

/** Saves files into Android's Downloads folder. */
class Downloads(c: Context) {
    class Job(val name: String, val size: Long, val type: String) {
        @Volatile var done = 0L
        @Volatile var stopped = false
        var file: Uri? = null
        var running = true
        var failed = false
    }

    val jobs = ArrayList<Job>()
    private val files = c.applicationContext.contentResolver
    private val work = Executors.newFixedThreadPool(3)
    private val main = Handler(Looper.getMainLooper())

    fun describe(r: WebResponse): Job {
        fun head(n: String) = r.headers.entries.find { it.key.equals(n, true) }?.value
        val told = head("content-type")?.substringBefore(';')?.trim()?.lowercase()
        val types = MimeTypeMap.getSingleton()
        val name = Address.fileName(head("content-disposition"), r.uri, told, types::getExtensionFromMimeType)
        // The ending decides what Android does with the file, so the type has to agree with it.
        val type = types.getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream"
        return Job(name, head("content-length")?.toLongOrNull() ?: -1, type)
    }

    fun start(r: WebResponse, job: Job, finished: (Job) -> Unit) {
        val body = r.body ?: run { job.running = false; job.failed = true; finished(job); return }
        jobs.add(0, job)
        r.setReadTimeoutMillis(60_000)
        work.execute {
            var uri: Uri? = null
            try {
                body.use { from ->
                    uri = files.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, ContentValues().apply {
                        put(MediaStore.MediaColumns.DISPLAY_NAME, job.name)
                        put(MediaStore.MediaColumns.MIME_TYPE, job.type)
                        put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
                        put(MediaStore.MediaColumns.IS_PENDING, 1)
                    }) ?: throw java.io.IOException("no place to save")
                    (files.openOutputStream(uri!!) ?: throw java.io.IOException("cannot write")).use { to ->
                        val part = ByteArray(1 shl 16)
                        while (true) {
                            if (job.stopped) throw java.io.IOException("stopped")
                            val n = from.read(part)
                            if (n < 0) break
                            to.write(part, 0, n)
                            job.done += n
                        }
                    }
                }
                files.update(uri!!, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
                job.file = uri
            } catch (_: Exception) {
                job.failed = true
                uri?.let { runCatching { files.delete(it, null, null) } }
            }
            main.post { job.running = false; finished(job) }
        }
    }
}
