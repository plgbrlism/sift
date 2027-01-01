package app.sift.android.ui.components

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.media.MediaMetadataRetriever
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicLong

private val thumbnailCacheBytes = (Runtime.getRuntime().maxMemory() / 16)
    .toInt()
    .coerceIn(8 * 1024 * 1024, 24 * 1024 * 1024)
private const val maxDiskBytes = 64L * 1024 * 1024
private val decodeLimiter = Semaphore(1)
private val trimCounter = AtomicLong()
private val diskLock = Any()

private val thumbnailCache = object : LruCache<String, ImageBitmap>(thumbnailCacheBytes) {
    override fun sizeOf(key: String, value: ImageBitmap): Int = value.width * value.height * 4
}

private fun thumbnailKey(file: File, targetPx: Int): String =
    "${file.absolutePath}:$targetPx:${file.lastModified()}:${file.length()}"

private fun diskName(key: String): String {
    val digest = MessageDigest.getInstance("SHA-256").digest(key.toByteArray())
    return "${digest.joinToString("") { "%02x".format(it) }}.img"
}

private fun trimDiskCache(diskDir: File) {
    val files = diskDir.listFiles { file ->
        file.isFile && (file.name.endsWith(".img") || file.name.endsWith(".tmp"))
    } ?: return
    var total = files.sumOf { it.length() }
    if (total <= maxDiskBytes) return
    files.sortedBy { it.lastModified() }.forEach { file ->
        if (total <= maxDiskBytes) return@forEach
        val size = file.length()
        if (file.delete()) total -= size
    }
}

private suspend fun loadThumbnail(file: File, targetPx: Int, diskDir: File): ImageBitmap? {
    if (!file.isFile) return null
    val key = thumbnailKey(file, targetPx)
    thumbnailCache.get(key)?.let { return it }
    val disk = File(diskDir, diskName(key))
    currentCoroutineContext().ensureActive()
    val bitmap = decodeLimiter.withPermit {
        currentCoroutineContext().ensureActive()
        val cached = if (disk.isFile) {
            runCatching { BitmapFactory.decodeFile(disk.absolutePath) }.getOrNull()?.also {
                disk.setLastModified(System.currentTimeMillis())
            }
        } else {
            null
        }
        cached ?: decodeThumbnail(file, targetPx)
    } ?: return null
    currentCoroutineContext().ensureActive()
    if (!disk.isFile) {
        synchronized(diskLock) {
            runCatching {
                diskDir.mkdirs()
                val tmp = File(diskDir, "${disk.name}.${System.nanoTime()}.tmp")
                FileOutputStream(tmp).use { out ->
                    bitmap.compress(Bitmap.CompressFormat.JPEG, 86, out)
                }
                if (!tmp.renameTo(disk)) tmp.delete()
            }
            if (trimCounter.getAndIncrement() % 64L == 0L) trimDiskCache(diskDir)
        }
    }
    return bitmap.asImageBitmap().also { thumbnailCache.put(key, it) }
}

private fun decodeThumbnail(file: File, targetPx: Int): Bitmap? =
    if (file.extension.lowercase() in setOf("mp4", "mov", "mkv", "webm", "m4v")) {
        runCatching {
            MediaMetadataRetriever().use { retriever ->
                retriever.setDataSource(file.absolutePath)
                retriever.getScaledFrameAtTime(
                    0,
                    MediaMetadataRetriever.OPTION_CLOSEST_SYNC,
                    targetPx,
                    targetPx,
                )
            }
        }.getOrNull()
    } else {
        runCatching {
            val source = ImageDecoder.createSource(file)
            ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val maxSide = maxOf(info.size.width, info.size.height)
                val scale = (targetPx.toFloat() / maxSide).coerceAtMost(1f)
                decoder.setTargetSize(
                    (info.size.width * scale).toInt().coerceAtLeast(1),
                    (info.size.height * scale).toInt().coerceAtLeast(1),
                )
            }
        }.getOrNull()
    }

@Composable
fun MediaThumbnail(
    path: String,
    libraryRoot: String,
    modifier: Modifier = Modifier,
    contentDescription: String? = null,
    contentScale: ContentScale = ContentScale.Crop,
) {
    val context = LocalContext.current
    val file = remember(path, libraryRoot) {
        File(path).takeIf { it.isAbsolute } ?: File(libraryRoot, path)
    }
    val diskDir = remember(context) { File(context.cacheDir, "sift/thumbs") }
    val bitmap by produceState<ImageBitmap?>(initialValue = null, file) {
        value = withContext(Dispatchers.IO) { loadThumbnail(file, 320, diskDir) }
    }
    Box(
        modifier = modifier.background(MaterialTheme.colorScheme.surfaceContainerHighest),
        contentAlignment = Alignment.Center,
    ) {
        val image = bitmap
        if (image != null) {
            Image(
                bitmap = image,
                contentDescription = contentDescription,
                contentScale = contentScale,
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

private inline fun <T : AutoCloseable?, R> T.use(block: (T) -> R): R {
    try {
        return block(this)
    } finally {
        this?.close()
    }
}
