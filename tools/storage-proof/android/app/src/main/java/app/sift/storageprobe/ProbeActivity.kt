package app.sift.storageprobe

import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.widget.TextView
import org.json.JSONObject
import java.io.File

class ProbeActivity : Activity() {
    companion object {
        init {
            System.loadLibrary("storage_probe")
        }
    }

    external fun runNative(root: String, result: String, localCache: String, deviceJson: String): String
    external fun runLockHold(lockPath: String, readyPath: String, holdMs: Long): String
    external fun runFailpointJournal(root: String, point: String): String
    external fun runSqliteCrash(dbPath: String, rows: Int): String
    external fun runSqliteCheck(dbPath: String): String
    external fun runAtomicFailpoint(path: String, point: String, generation: Long, size: Int): String
    external fun metadata(): String

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val status = TextView(this)
        setContentView(status)

        val mode = intent.getStringExtra("mode") ?: "session"
        val root = intent.getStringExtra("root")
        if (root.isNullOrEmpty()) {
            status.text = "missing root extra"
            return
        }
        val localCache = intent.getStringExtra("local_cache")
            ?: File(cacheDir, "sift-storage-proof").absolutePath
        val result = intent.getStringExtra("result")
            ?: File(root, "results/app-session.json").absolutePath

        if (mode == "session" && !Environment.isExternalStorageManager()) {
            status.text = "MANAGE_EXTERNAL_STORAGE not granted"
            return
        }

        Thread {
            val message = try {
                when (mode) {
                    "session" -> {
                        File(result).parentFile?.mkdirs()
                        val device = JSONObject()
                            .put("manufacturer", Build.MANUFACTURER)
                            .put("model", Build.MODEL)
                            .put("fingerprint", Build.FINGERPRINT)
                            .put("android_release", Build.VERSION.RELEASE)
                            .put("android_api", Build.VERSION.SDK_INT)
                            .put("app_package", applicationContext.packageName)
                            .toString()
                        runNative(root, result, localCache, device)
                    }
                    "lockhold" -> {
                        val ready = intent.getStringExtra("ready")
                            ?: File(root, "results/app-lock-ready").absolutePath
                        File(ready).parentFile?.mkdirs()
                        runLockHold(
                            File(root, "Sift/.sift/lock").absolutePath,
                            ready,
                            intent.getLongExtra("hold_ms", 60000),
                        )
                    }
                    "journalfail" -> {
                        File(root, "fixtures/journal").mkdirs()
                        runFailpointJournal(
                            root,
                            intent.getStringExtra("point")
                                ?: "after_intent_sync_before_mutation",
                        )
                    }
                    "sqlitecrash" -> {
                        val db = intent.getStringExtra("db_path")
                            ?: File(localCache, "app-local-crash.sqlite").absolutePath
                        File(db).parentFile?.mkdirs()
                        runSqliteCrash(db, intent.getIntExtra("rows", 1000))
                    }
                    "sqlitecheck" -> {
                        val db = intent.getStringExtra("db_path")
                            ?: File(localCache, "app-local-crash.sqlite").absolutePath
                        val out = intent.getStringExtra("result")
                            ?: File(root, "results/app-sqlite-check.json").absolutePath
                        val json = runSqliteCheck(db)
                        File(out).parentFile?.mkdirs()
                        File(out).writeText(json)
                        json
                    }
                    "atomicfail" -> {
                        val path = intent.getStringExtra("path")
                            ?: File(root, "fixtures/atomic-host.json").absolutePath
                        File(path).parentFile?.mkdirs()
                        runAtomicFailpoint(
                            path,
                            intent.getStringExtra("point") ?: "tmp_written",
                            intent.getLongExtra("generation", 1),
                            intent.getIntExtra("size", 4096),
                        )
                    }
                    else -> "unknown mode: $mode"
                }
            } catch (t: Throwable) {
                "error: ${t.javaClass.simpleName}: ${t.message}"
            }
            runOnUiThread { status.text = message }
        }.start()
    }
}
