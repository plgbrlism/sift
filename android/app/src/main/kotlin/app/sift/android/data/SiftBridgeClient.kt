package app.sift.android.data

import android.util.Log
import app.sift.android.SiftNative

import org.json.JSONArray
import org.json.JSONObject

class BridgeException(
    val code: String,
    val stage: String,
    override val message: String,
    val retryable: Boolean = false,
) : Exception(message)

fun Throwable.friendlyMessage(): String {
    val error = this as? BridgeException
    if (error == null) {
        Log.e("Sift", "Unexpected failure", this)
        return message?.takeIf { it.isNotBlank() } ?: "Something went wrong. Try again."
    }
    Log.w("Sift", "Bridge failure code=${error.code} stage=${error.stage} message=${error.message}")
    val raw = error.message.trim()
    return when (error.code) {
        "catalog_busy" -> "The folder is still busy. Wait a moment, then try again."
        "permission" -> "File access was revoked. Restore access to scan or apply."
        "not_found" -> "That folder or file was not found."
        "cancelled" -> "Stopped."
        "conflict" -> "Files changed since the plan. Refresh the plan."
        else -> when {
            raw.isBlank() || raw.contains("bridge request", ignoreCase = true) ||
                raw.contains("catalog busy", ignoreCase = true) -> "Something went wrong. Try again."
            else -> raw
        }
    }
}

data class JobProgress(
    val phase: String = "queued",
    val done: Long = 0,
    val total: Long = 0,
    val unit: String = "items",
    val message: String = "",
    val stopping: Boolean = false,
)

data class JobOutcome(
    val state: String,
    val result: JSONObject?,
    val error: BridgeException?,
)

object SiftBridgeClient {
    const val VERSION = 1
    private var sequence = 0L

    @Synchronized
    fun nextRequestId(prefix: String): String = "$prefix-${++sequence}"

    fun hello(): JSONObject = requestJson { SiftNative.nativeHello() }

    fun open(op: String, payload: JSONObject): JSONObject {
        val request = JSONObject()
            .put("version", VERSION)
            .put("op", op)
            .put("request_id", nextRequestId("open"))
            .put("payload", payload)
        return requestJson { SiftNative.nativeOpen(request.toString()) }
    }

    fun call(handle: Long, op: String, payload: JSONObject = JSONObject()): JSONObject {
        val request = JSONObject()
            .put("version", VERSION)
            .put("op", op)
            .put("request_id", nextRequestId("call"))
            .put("payload", payload)
        return requestJson { SiftNative.nativeCall(handle, request.toString()) }
    }

    fun startJob(handle: Long, op: String, payload: JSONObject): String {
        val request = JSONObject()
            .put("version", VERSION)
            .put("op", op)
            .put("request_id", nextRequestId("job"))
            .put("payload", payload)
        val response = requestJson { SiftNative.nativeStartJob(handle, request.toString()) }
        return response.getJSONObject("result").getString("job_id")
    }

    fun jobStatus(handle: Long, jobId: String): JSONObject {
        val response = call(handle, "job.status", JSONObject().put("job_id", jobId))
        return response.getJSONObject("result")
    }

    fun cancelJob(handle: Long, jobId: String) {
        call(handle, "job.cancel", JSONObject().put("job_id", jobId))
    }

    fun close(handle: Long) {
        val request = JSONObject().put("request_id", nextRequestId("close"))
        val response = requestJson { SiftNative.nativeClose(handle) }
        if (!response.optBoolean("ok")) throw response.toError()
    }

    fun waitJob(
        handle: Long,
        jobId: String,
        onProgress: ((JobProgress) -> Unit)? = null,
    ): JobOutcome {
        while (true) {
            val status = jobStatus(handle, jobId)
            val progressJson = status.optJSONObject("progress")
            if (progressJson != null) {
                onProgress?.invoke(
                    JobProgress(
                        phase = progressJson.optString("phase", "running"),
                        done = progressJson.optLong("done", 0),
                        total = progressJson.optLong("total", 0),
                        unit = progressJson.optString("unit", "items"),
                        message = progressJson.optString("message", ""),
                        stopping = progressJson.optBoolean("stopping", false),
                    ),
                )
            }
            val state = status.getString("state")
            if (state in setOf("succeeded", "failed", "stopped")) {
                val error = status.optJSONObject("error")?.let { it.toError() }
                return JobOutcome(state, status.optJSONObject("result"), error)
            }
            Thread.sleep(100)
        }
    }

    private fun requestJson(call: () -> String): JSONObject {
        var attempt = 0
        while (true) {
            val response = JSONObject(call())
            if (response.optBoolean("ok")) return response
            val error = response.toError()
            if (error.code == "catalog_busy" && attempt < 20) {
                attempt++
                Thread.sleep(150)
                continue
            }
            throw error
        }
    }

    private fun JSONObject.toError(): BridgeException {
        val error = optJSONObject("error")
        return BridgeException(
            code = error?.optString("code") ?: "internal",
            stage = error?.optString("stage") ?: "bridge",
            message = error?.optString("message")?.takeIf { it.isNotBlank() }
                ?: "Something went wrong. Try again.",
            retryable = error?.optBoolean("retryable") ?: false,
        )
    }

    fun JSONObject.array(name: String): JSONArray = optJSONArray(name) ?: JSONArray()
}
