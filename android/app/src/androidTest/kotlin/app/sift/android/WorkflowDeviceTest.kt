package app.sift.android

import android.graphics.Bitmap
import android.graphics.Color
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.io.FileOutputStream
import java.util.TimeZone

@RunWith(AndroidJUnit4::class)
class WorkflowDeviceTest {
    @Test
    fun fullBridgeWorkflow() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.filesDir, "workflow-fixture").apply { deleteRecursively(); mkdirs() }
        val pictures = File(root, "Pictures").apply { mkdirs() }
        fun jpeg(name: String, color: Int) {
            val bmp = Bitmap.createBitmap(128, 128, Bitmap.Config.ARGB_8888)
            bmp.eraseColor(color)
            FileOutputStream(File(pictures, name)).use { out ->
                bmp.compress(Bitmap.CompressFormat.JPEG, 90, out)
                out.fd.sync()
            }
        }
        jpeg("a.jpg", Color.RED)
        jpeg("b.jpg", Color.BLUE)
        java.nio.file.Files.copy(File(pictures, "a.jpg").toPath(), File(pictures, "a-dup.jpg").toPath())
        val cache = File(context.cacheDir, "sift")
        val open = JSONObject(SiftNative.nativeOpen(JSONObject().put("version", 1).put("op", "library.init")
            .put("request_id", "init").put("payload", JSONObject().put("root", root.absolutePath)
                .put("cache_dir", cache.absolutePath).put("name", "Workflow")
                .put("time_zone", TimeZone.getDefault().id)).toString()))
        assertTrue(open.toString(), open.optBoolean("ok"))
        val handle = open.getJSONObject("result").getLong("handle")
        fun call(op: String, payload: JSONObject = JSONObject()): JSONObject {
            val r = JSONObject(SiftNative.nativeCall(handle, JSONObject().put("version", 1).put("op", op)
                .put("request_id", "req-$op").put("payload", payload).toString()))
            if (!r.optBoolean("ok")) throw AssertionError("$op failed: $r")
            return r.getJSONObject("result")
        }
        fun job(op: String, payload: JSONObject): JSONObject {
            val r = JSONObject(SiftNative.nativeStartJob(handle, JSONObject().put("version", 1).put("op", op)
                .put("request_id", "job-$op").put("payload", payload).toString()))
            assertTrue("start $op: $r", r.optBoolean("ok"))
            val jobId = r.getJSONObject("result").getString("job_id")
            repeat(600) {
                val s = call("job.status", JSONObject().put("job_id", jobId))
                val state = s.optString("state")
                if (state == "succeeded") return s.getJSONObject("result")
                if (state == "failed" || state == "stopped") throw AssertionError("$op $state: $s")
                Thread.sleep(100)
            }
            throw AssertionError("$op timeout")
        }
        val steps = JSONArray()
        fun step(name: String, value: Any) { steps.put(JSONObject().put("step", name).put("ok", true)); Log.i("SiftWorkflow", "$name => $value") }

        val scan = job("library.scan", JSONObject())
        step("scan", scan)
        val datePlan = job("plan.create", JSONObject().put("mode", "date.calendar").put("granularity", "week").put("layout", "flat"))
        val dateId = datePlan.getString("plan_id")
        val applied = job("plan.apply", JSONObject().put("plan_id", dateId))
        assertEquals("applied", applied.optString("state"))
        step("date.apply", applied)
        val history = call("history.list")
        assertTrue(history.getJSONArray("operations").length() > 0)
        val opId = applied.optString("operation_id")
        val undoPlan = call("undo.prepare", JSONObject().put("operation_id", opId)).getJSONObject("plan")
        val undoApplied = job("plan.apply", JSONObject().put("plan_id", undoPlan.getString("plan_id")))
        assertEquals("applied", undoApplied.optString("state"))
        step("undo", undoApplied)
        val dedup = call("duplicate.plan", JSONObject().put("kinds", JSONArray(listOf("exact"))))
        val dedupId = dedup.getString("plan_id")
        val groups = call("duplicate.groups", JSONObject().put("plan_id", dedupId))
        assertTrue(groups.getJSONArray("groups").length() > 0)
        step("duplicate.groups", groups.getJSONArray("groups").length())
        val cleanPlan = call("duplicate.clean.create", JSONObject().put("plan_id", dedupId))
        val cleanApplied = job("plan.apply", JSONObject().put("plan_id", cleanPlan.getString("plan_id")))
        assertEquals("applied", cleanApplied.optString("state"))
        val trash = call("trash.list")
        assertTrue(trash.getJSONArray("items").length() > 0)
        step("clean+trash", cleanApplied)
        val trashItems = trash.getJSONArray("items")
        val restoreIds = JSONArray()
        for (i in 0 until trashItems.length()) restoreIds.put(trashItems.getJSONObject(i).getString("trash_id"))
        val restorePlan = call("trash.restore.plan", JSONObject().put("ids", restoreIds))
        val restoreApplied = job("plan.apply", JSONObject().put("plan_id", restorePlan.getString("plan_id")))
        assertEquals("applied", restoreApplied.optString("state"))
        step("trash.restore", restoreApplied)
        val report = JSONObject().put("steps", steps).toString()
        Log.i("SiftWorkflow", "REPORT=$report")
        val file = File(context.getExternalFilesDir(null), "workflow-device-report.json")
        file.parentFile?.mkdirs()
        file.writeText(steps.toString(2))
    }
}
