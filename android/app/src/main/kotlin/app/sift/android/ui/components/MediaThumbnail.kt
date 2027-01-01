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
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream

private val thumbnailCacheBytes = (Runtime.getRuntime().maxMemory() / 12)
    .toInt()
    .coerceIn(8 * 1024 * 1024, 48 * 1024 * 1024)

private val thumbnailCache = object : LruCache<String, ImageBitmap>(thumbnailCacheBytes) {
    override fun sizeOf(key: String, value: ImageBitmap): Int = value.width * value.height * 4
}

private fun thumbnailKey(file: File, targetPx: Int): String =
    "${file.absolutePath}:$targetPx:${file.lastModified()}:${file.length()}"

private fun loadThumbnail(file: File, targetPx: Int, diskDir: File): ImageBitmap? {
    if (!file.isFile) return null
    val key = thumbnailKey(file, targetPx)
    thumbnailCache.get(key)?.let { return it }
    val disk = File(diskDir, "${key.hashCode()}.img")
    if (disk.isFile) {
        val cached = runCatching { BitmapFactory.decodeFile(disk.absolutePath) }.getOrNull()
        if (cached != null) {
            return cached.asImageBitmap().also { thumbnailCache.put(key, it) }
        }
    }
    val bitmap: Bitmap? = if (file.extension.lowercase() in setOf("mp4", "mov", "mkv", "webm", "m4v")) {
        runCatching {
            MediaMetadataRetriever().use { retriever ->
                retriever.setDataSource(file.absolutePath)
                retriever.getFrameAtTime(0)
            }
        }.getOrNull()
    } else {
        runCatching {
            val source = ImageDecoder.createSource(file)
            ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
                decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                val maxSide = maxOf(info.size.width, info.size.height)
                var sample = 1
                while (maxSide / sample > targetPx * 2) sample *= 2
                decoder.setTargetSampleSize(sample)
            }
        }.getOrNull()
    }
    if (bitmap != null) {
        runCatching {
            diskDir.mkdirs()
            val tmp = File(diskDir, "${disk.name}.tmp")
            FileOutputStream(tmp).use { out ->
                bitmap.compress(Bitmap.CompressFormat.JPEG, 86, out)
            }
            if (!tmp.renameTo(disk)) tmp.delete()
        }
    }
    return bitmap?.asImageBitmap()?.also { thumbnailCache.put(key, it) }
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
    val initial = remember(file) { thumbnailCache.get(thumbnailKey(file, 320)) }
    val diskDir = remember(context) { File(context.cacheDir, "sift/thumbs") }
    val bitmap by produceState<ImageBitmap?>(initialValue = initial, file) {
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
