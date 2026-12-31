package app.sift.android

import android.graphics.Bitmap
import android.graphics.Color
import android.os.Debug
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.io.FileOutputStream
import java.util.TimeZone

@RunWith(AndroidJUnit4::class)
class SoakDeviceTest {
    @Test
    fun s2ThirtyMinuteSoak() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val modelDir = app.sift.android.model.ModelImporter.modelDir(
            context,
            app.sift.android.model.ModelImporter.S2_ID,
        )
        assumeTrue("model not staged", modelDir.isDirectory)
        val root = File(context.filesDir, "soak-fixture").apply { deleteRecursively(); mkdirs() }
        val pictures = File(root, "Pictures").apply { mkdirs() }
        for (i in 1..4) {
            val bmp = Bitmap.createBitmap(256, 256, Bitmap.Config.ARGB_8888)
            bmp.eraseColor(if (i < 3) Color.RED else Color.BLUE)
            FileOutputStream(File(pictures, "soak-$i.jpg")).use { bmp.compress(Bitmap.CompressFormat.JPEG, 90, it) }
        }
        val cache = File(context.cacheDir, "sift")
        val open = JSONObject(SiftNative.nativeOpen(JSONObject().put("version", 1).put("op", "library.init")
            .put("request_id", "soak-init").put("payload", JSONObject().put("root", root.absolutePath)
                .put("cache_dir", cache.absolutePath).put("name", "Soak")
                .put("time_zone", TimeZone.getDefault().id)).toString()))
        assertTrue(open.toString(), open.optBoolean("ok"))
        val initResult = open.getJSONObject("result")
        val handle = initResult.getLong("handle")
        val libraryId = initResult.getString("library_id")
        val semanticDb = File(cache, "$libraryId/semantic.sqlite")
        fun call(op: String): JSONObject {
            val r = JSONObject(SiftNative.nativeCall(handle, JSONObject().put("version", 1).put("op", op)
                .put("request_id", "soak-$op-${System.currentTimeMillis()}").put("payload", JSONObject()).toString()))
            assertTrue("$op: $r", r.optBoolean("ok"))
            return r.getJSONObject("result")
        }
        val samples = JSONArray()
        var iterations = 0
        var failures = 0
        val start = System.currentTimeMillis()
        var maxHwmKb = 0L
        var maxPssKb = 0L
        while (System.currentTimeMillis() - start < 1_800_000L) {
            semanticDb.delete()
            File(semanticDb.path + "-journal").delete()
            File(semanticDb.path + "-wal").delete()
            File(semanticDb.path + "-shm").delete()
            val text = File("/proc/self/status").readText()
            fun kb(key: String): Long = Regex("^$key:\\s+(\\d+) kB", RegexOption.MULTILINE)
                .find(text)?.groupValues?.get(1)?.toLongOrNull() ?: 0L
            val hwm = kb("VmHWM")
            val pss = Debug.MemoryInfo().also { Debug.getMemoryInfo(it) }.totalPss.toLong()
            maxHwmKb = maxOf(maxHwmKb, hwm)
            maxPssKb = maxOf(maxPssKb, pss)
            val index = call("semantic.index")
            val failed = index.optInt("failed")
            if (index.optInt("indexed") < 1 || failed > 0) failures++
            val groups = call("semantic.groups")
            iterations++
            if (iterations == 1 || iterations % 10 == 0) {
                samples.put(JSONObject()
                    .put("iteration", iterations)
                    .put("elapsed_s", ((System.currentTimeMillis() - start) / 1000).toInt())
                    .put("vm_hwm_kb", hwm)
                    .put("pss_kb", pss)
                    .put("indexed", index.optInt("indexed"))
                    .put("failed", failed)
                    .put("groups", groups.getJSONArray("groups").length()))
                Log.i("SiftSoak", "iter=$iterations elapsed=${(System.currentTimeMillis() - start) / 1000}s hwm=${hwm}kB pss=${pss}kB indexed=${index.optInt("indexed")} failed=$failed")
                val partial = JSONObject()
                    .put("partial", true)
                    .put("model_id", app.sift.android.model.ModelImporter.S2_ID)
                    .put("elapsed_seconds", (System.currentTimeMillis() - start) / 1000.0)
                    .put("iterations", iterations)
                    .put("failures", failures)
                    .put("max_vm_hwm_kb", maxHwmKb)
                    .put("max_pss_kb", maxPssKb)
                    .put("samples", samples)
                val partialFile = File(context.getExternalFilesDir(null), "soak-report.json")
                partialFile.parentFile?.mkdirs()
                partialFile.writeText(partial.toString(2))
            }
        }
        val report = JSONObject()
            .put("model_id", app.sift.android.model.ModelImporter.S2_ID)
            .put("duration_seconds", ((System.currentTimeMillis() - start) / 1000.0))
            .put("iterations", iterations)
            .put("failures", failures)
            .put("max_vm_hwm_kb", maxHwmKb)
            .put("max_pss_kb", maxPssKb)
            .put("samples", samples)
        val file = File(context.getExternalFilesDir(null), "soak-report.json")
        file.parentFile?.mkdirs()
        file.writeText(report.toString(2))
        Log.i("SiftSoak", "FINAL=$report")
        assertEquals(0, failures)
    }
}
