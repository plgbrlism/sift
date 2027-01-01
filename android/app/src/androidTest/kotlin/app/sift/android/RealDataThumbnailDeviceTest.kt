package app.sift.android

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.ExifInterface
import android.media.MediaMetadataRetriever
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.sift.android.ui.components.MediaThumbnail
import app.sift.android.ui.model.ThemeMode
import app.sift.android.ui.theme.SiftTheme
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.io.FileOutputStream
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

@RunWith(AndroidJUnit4::class)
class RealDataThumbnailDeviceTest {
    @get:Rule
    val rule = createAndroidComposeRule<ComponentActivity>()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val root = File("/sdcard/Pictures/Cleanup")
    private val takeout = File(root, "Takeout")

    private fun requireReal() {
        val args = InstrumentationRegistry.getArguments()
        assumeTrue("needs -e realdata 1", args.getString("realdata") == "1")
        assumeTrue("missing Takeout", takeout.isDirectory)
    }

    private fun renderAndCapture(path: File) {
        rule.setContent {
            SiftTheme(themeMode = ThemeMode.Light) {
                MediaThumbnail(
                    path = path.absolutePath,
                    libraryRoot = root.absolutePath,
                    modifier = Modifier.width(300.dp).height(100.dp).testTag("thumb"),
                    contentScale = ContentScale.Fit,
                )
            }
        }
        rule.waitForIdle()
        Thread.sleep(1500)
        rule.waitForIdle()
    }

    private fun bbox(bitmap: Bitmap): IntArray {
        val bg = bitmap.getPixel(1, 1)
        val br = android.graphics.Color.red(bg)
        val bgc = android.graphics.Color.green(bg)
        val bb = android.graphics.Color.blue(bg)
        var minX = bitmap.width
        var minY = bitmap.height
        var maxX = -1
        var maxY = -1
        var pixelCount = 0
        val step = 2
        var y = 0
        while (y < bitmap.height) {
            var x = 0
            while (x < bitmap.width) {
                val c = bitmap.getPixel(x, y)
                val d = abs(android.graphics.Color.red(c) - br) +
                    abs(android.graphics.Color.green(c) - bgc) +
                    abs(android.graphics.Color.blue(c) - bb)
                if (d > 30) {
                    minX = min(minX, x)
                    maxX = max(maxX, x)
                    minY = min(minY, y)
                    maxY = max(maxY, y)
                    pixelCount++
                }
                x += step
            }
            y += step
        }
        return intArrayOf(minX, minY, maxX, maxY, pixelCount)
    }

    private fun saveShot(name: String, bitmap: Bitmap) {
        val dir = File(context.getExternalFilesDir(null), "thumbs-real")
        dir.mkdirs()
        FileOutputStream(File(dir, "$name.png")).use {
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)
        }
    }

    @Test
    fun portraitPhotoExifOrientationPixels() {
        requireReal()
        var candidate: File? = null
        var storedW = 0
        var storedH = 0
        var orientation = ExifInterface.ORIENTATION_NORMAL
        for (f in takeout.walkTopDown()) {
            if (!f.isFile) continue
            val ext = f.extension.lowercase()
            if (ext != "jpg" && ext != "jpeg") continue
            if (f.length() < 20_000) continue
            val exif = runCatching { ExifInterface(f.absolutePath) }.getOrNull() ?: continue
            val o = exif.getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
            if (o != ExifInterface.ORIENTATION_ROTATE_90 && o != ExifInterface.ORIENTATION_ROTATE_270) continue
            val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeFile(f.absolutePath, opts)
            if (opts.outWidth <= 0 || opts.outHeight <= 0) continue
            if (opts.outWidth.toDouble() / opts.outHeight < 1.15) continue
            candidate = f
            storedW = opts.outWidth
            storedH = opts.outHeight
            orientation = o
            break
        }
        assumeTrue("no real rotated portrait photo found", candidate != null)
        val file = candidate!!
        val rotated = orientation == ExifInterface.ORIENTATION_ROTATE_90 ||
            orientation == ExifInterface.ORIENTATION_ROTATE_270
        val displayW = if (rotated) storedH else storedW
        val displayH = if (rotated) storedW else storedH
        val expectedAspect = displayW.toDouble() / displayH
        val unrotatedAspect = storedW.toDouble() / storedH
        renderAndCapture(file)
        val bmp = rule.onNodeWithTag("thumb").captureToImage().asAndroidBitmap()
        saveShot("photo-orientation", bmp)
        val b = bbox(bmp)
        val bw = b[2] - b[0] + 1
        val bh = b[3] - b[1] + 1
        val measuredAspect = bw.toDouble() / bh
        val report = JSONObject()
            .put("file", file.absolutePath)
            .put("orientation", orientation)
            .put("stored", "${storedW}x$storedH")
            .put("expected_display_aspect", expectedAspect)
            .put("unrotated_aspect", unrotatedAspect)
            .put("measured_aspect", measuredAspect)
            .put("bbox", "${bw}x$bh")
            .put("non_bg_pixels", b[4])
        val out = File(context.getExternalFilesDir(null), "realdata-thumb-photo.json")
        out.writeText(report.toString(2))
        val errExpected = abs(measuredAspect - expectedAspect)
        val errUnrotated = abs(measuredAspect - unrotatedAspect)
        assertTrue("thumbnail blank: $report", b[4] > 1000)
        assertTrue("expected oriented aspect $expectedAspect, got $measuredAspect ($report)", errExpected < 0.3)
        assertTrue("aspect matches unrotated $unrotatedAspect, orientation ignored ($report)", errExpected < errUnrotated)
    }

    @Test
    fun videoThumbnailPixels() {
        requireReal()
        var candidate: File? = null
        var rotation = 0
        var width = 0
        var height = 0
        for (f in takeout.walkTopDown()) {
            if (!f.isFile) continue
            val ext = f.extension.lowercase()
            if (ext !in setOf("mp4", "mov", "mkv", "webm", "m4v")) continue
            if (f.length() < 50_000) continue
            val mmr = MediaMetadataRetriever()
            val ok = runCatching {
                mmr.setDataSource(f.absolutePath)
                rotation = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)?.toIntOrNull() ?: 0
                width = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)?.toIntOrNull() ?: 0
                height = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)?.toIntOrNull() ?: 0
            }.isSuccess
            mmr.release()
            if (!ok || width <= 0 || height <= 0) continue
            if (rotation == 90 || rotation == 270) {
                candidate = f
                break
            }
            if (candidate == null) candidate = f
        }
        assumeTrue("no real video found", candidate != null)
        val file = candidate!!
        val swapped = rotation == 90 || rotation == 270
        val displayW = if (swapped) height else width
        val displayH = if (swapped) width else height
        val expectedAspect = displayW.toDouble() / displayH
        val unrotatedAspect = width.toDouble() / height
        renderAndCapture(file)
        val bmp = rule.onNodeWithTag("thumb").captureToImage().asAndroidBitmap()
        saveShot("video-thumbnail", bmp)
        val b = bbox(bmp)
        val bw = b[2] - b[0] + 1
        val bh = b[3] - b[1] + 1
        val measuredAspect = bw.toDouble() / bh
        val report = JSONObject()
            .put("file", file.absolutePath)
            .put("rotation", rotation)
            .put("size", "${width}x$height")
            .put("expected_aspect", expectedAspect)
            .put("measured_aspect", measuredAspect)
            .put("bbox", "${bw}x$bh")
            .put("non_bg_pixels", b[4])
        val out = File(context.getExternalFilesDir(null), "realdata-thumb-video.json")
        out.writeText(report.toString(2))
        assertTrue("video thumbnail blank: $report", b[4] > 1000)
        if (swapped) {
            assertTrue("video rotation ignored $report", abs(measuredAspect - expectedAspect) < 0.3)
        }
    }
}
