package app.sift.android

import android.graphics.Bitmap
import android.graphics.Color
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.io.FileOutputStream
import java.util.TimeZone

@RunWith(AndroidJUnit4::class)
class SemanticDeviceTest {
    @Test
    fun localSemanticIndexAndGroups() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.filesDir, "semantic-fixture").apply { deleteRecursively(); mkdirs() }
        val pictures = File(root, "Pictures").apply { mkdirs() }
        for (i in 1..3) {
            val bitmap = Bitmap.createBitmap(256, 256, Bitmap.Config.ARGB_8888)
            bitmap.eraseColor(if (i == 1) Color.RED else Color.rgb(200, 30 + i * 10, 20))
            FileOutputStream(File(pictures, "photo-$i.jpg")).use { out ->
                bitmap.compress(Bitmap.CompressFormat.JPEG, 90, out)
                out.fd.sync()
            }
        }
        val cache = File(context.cacheDir, "sift")
        val initPayload = JSONObject()
            .put("root", root.absolutePath)
            .put("cache_dir", cache.absolutePath)
            .put("name", "Semantic fixture")
            .put("time_zone", TimeZone.getDefault().id)
        val initResponse = JSONObject(SiftNative.nativeOpen(
            JSONObject().put("version", 1).put("op", "library.init")
                .put("request_id", "init-1").put("payload", initPayload).toString(),
        ))
        assertTrue(initResponse.toString(), initResponse.optBoolean("ok"))
        val handle = initResponse.getJSONObject("result").getLong("handle")
        fun call(op: String, payload: JSONObject = JSONObject()): JSONObject {
            val response = JSONObject(SiftNative.nativeCall(
                handle,
                JSONObject().put("version", 1).put("op", op)
                    .put("request_id", "req-$op").put("payload", payload).toString(),
            ))
            assertTrue("$op failed: $response", response.optBoolean("ok"))
            return response.getJSONObject("result")
        }
        val index = call("semantic.index")
        Log.i("SiftSemantic", "index=${index}")
        val groups = call("semantic.groups")
        Log.i("SiftSemantic", "groups=${groups}")
        val report = JSONObject().put("index", index).put("groups", groups)
        val reportFile = File(context.getExternalFilesDir(null), "semantic-device-report.json")
        reportFile.parentFile?.mkdirs()
        reportFile.writeText(report.toString(2))
        assertTrue("no images indexed: $index", index.optInt("indexed") >= 1)
        assertTrue(groups.has("groups"))
    }
}
