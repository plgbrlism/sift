package app.sift.android.model

import android.content.Context
import android.net.Uri
import android.os.StatFs
import android.provider.DocumentsContract
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.InputStream

data class ModelImportResult(
    val ok: Boolean,
    val modelId: String,
    val modelDir: String?,
    val message: String,
    val validationJson: String? = null,
)

object ModelImporter {
    const val S2_ID = "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX"
    const val S0_ID = "RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX"

    private val s2Files = listOf(
        "model_config.json",
        "open_clip_config.json",
        "special_tokens_map.json",
        "text.onnx",
        "text.onnx.data",
        "tokenizer.json",
        "tokenizer_config.json",
        "visual.onnx",
        "visual.onnx.data",
    )

    private val s0Files = s2Files

    private const val S2_BYTES = 404_816_488L
    private const val S0_BYTES = 305_503_819L
    private const val FREE_SPACE_MARGIN = 32L * 1024L * 1024L

    fun expectedFiles(modelId: String): List<String> {
        return when (resolveModelId(modelId)) {
            S2_ID -> s2Files
            S0_ID -> s0Files
            else -> throw IllegalArgumentException("unknown model id $modelId")
        }
    }

    fun resolveModelId(explicit: String?): String {
        if (explicit.isNullOrBlank() || explicit == S2_ID) return S2_ID
        if (explicit == S0_ID) return S0_ID
        throw IllegalArgumentException("unknown model id $explicit")
    }

    fun expectedBytes(modelId: String): Long =
        if (resolveModelId(modelId) == S2_ID) S2_BYTES else S0_BYTES

    fun modelDir(context: Context, modelId: String): File {
        val safe = resolveModelId(modelId).replace("/", "__")
        return File(context.cacheDir, "sift/models/$safe")
    }

    fun importFromTree(
        context: Context,
        treeUri: Uri,
        explicitModelId: String?,
    ): ModelImportResult {
        val modelId = resolveModelId(explicitModelId)
        val names = expectedFiles(modelId).toSet()
        val treeDocId = DocumentsContract.getTreeDocumentId(treeUri)
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, treeDocId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
        )
        val documents = LinkedHashMap<String, Pair<String, String>>()
        context.contentResolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
            while (cursor.moveToNext()) {
                val docId = cursor.getString(0)
                val name = cursor.getString(1)
                val mime = cursor.getString(2)
                if (name != null) documents[name] = docId to (mime ?: "")
            }
        } ?: return ModelImportResult(false, modelId, null, "cannot read selected folder")

        validateNameSet(names, documents.keys)?.let {
            return ModelImportResult(false, modelId, null, it)
        }

        return stageAndReplace(
            context,
            modelId,
            documents.mapValues { (_, pair) ->
                val uri = DocumentsContract.buildDocumentUriUsingTree(treeUri, pair.first)
                object : SourceEntry {
                    override val mime: String = pair.second
                    override fun open(): InputStream = context.contentResolver.openInputStream(uri)
                        ?: throw IllegalStateException("cannot open $uri")
                }
            },
        )
    }

    fun importFromDirectory(
        context: Context,
        sourceDir: File,
        explicitModelId: String?,
    ): ModelImportResult {
        val modelId = resolveModelId(explicitModelId)
        if (!sourceDir.isDirectory) {
            return ModelImportResult(false, modelId, null, "source directory missing: ${sourceDir.absolutePath}")
        }
        val names = expectedFiles(modelId).toSet()
        val files = sourceDir.listFiles() ?: return ModelImportResult(
            false, modelId, null, "cannot list source directory"
        )
        val found = files.associate { it.name to it }
        validateNameSet(names, found.keys)?.let {
            return ModelImportResult(false, modelId, null, it)
        }
        val dirs = files.filter { !it.isFile }
        if (dirs.isNotEmpty()) {
            return ModelImportResult(false, modelId, null, "unexpected directory: ${dirs.first().name}")
        }
        return stageAndReplace(
            context,
            modelId,
            found.mapValues { (_, file) ->
                object : SourceEntry {
                    override val mime: String = "application/octet-stream"
                    override fun open(): InputStream = FileInputStream(file)
                }
            },
        )
    }

    private interface SourceEntry {
        val mime: String
        fun open(): InputStream
    }

    private fun validateNameSet(expected: Set<String>, actual: Set<String>): String? {
        val missing = expected - actual
        val extra = actual - expected
        if (missing.isNotEmpty()) return "missing model files: ${missing.sorted().joinToString(", ")}"
        if (extra.isNotEmpty()) return "unexpected model files: ${extra.sorted().joinToString(", ")}"
        return null
    }

    private fun stageAndReplace(
        context: Context,
        modelId: String,
        entries: Map<String, SourceEntry>,
    ): ModelImportResult {
        val required = expectedBytes(modelId) + FREE_SPACE_MARGIN
        val stat = StatFs(context.cacheDir.absolutePath)
        if (stat.availableBytes < required) {
            return ModelImportResult(
                false,
                modelId,
                null,
                "not enough free cache space: need $required bytes, have ${stat.availableBytes}",
            )
        }

        val parent = File(context.cacheDir, "sift/models")
        if (!parent.isDirectory && !parent.mkdirs()) {
            return ModelImportResult(false, modelId, null, "cannot create model cache directory")
        }
        val temp = File(context.cacheDir, "sift/model-import-tmp-${System.nanoTime()}")
        if (!temp.mkdirs()) {
            return ModelImportResult(false, modelId, null, "cannot create import staging directory")
        }

        try {
            val names = expectedFiles(modelId)
            for (name in names) {
                if (Thread.currentThread().isInterrupted) {
                    throw InterruptedException("import cancelled")
                }
                val entry = entries.getValue(name)
                if (entry.mime.startsWith("vnd.android.document/directory")) {
                    throw IllegalStateException("model entry is a directory: $name")
                }
                val dst = File(temp, name)
                entry.open().use { input ->
                    FileOutputStream(dst).use { output ->
                        val buf = ByteArray(128 * 1024)
                        while (true) {
                            val n = input.read(buf)
                            if (n < 0) break
                            output.write(buf, 0, n)
                        }
                        output.fd.sync()
                    }
                }
            }

            val validationJson = ModelManifestData.validate(temp, modelId)
            val validation = JSONObject(validationJson)
            if (!validation.optBoolean("ok", false)) {
                return ModelImportResult(
                    false,
                    modelId,
                    null,
                    "model validation failed: ${validation.optJSONObject("error")?.optString("message")}",
                    validationJson,
                )
            }
            val result = validation.getJSONObject("result")
            if (result.optString("model_id") != modelId) {
                return ModelImportResult(
                    false,
                    modelId,
                    null,
                    "validated model id mismatch: ${result.optString("model_id")}",
                    validationJson,
                )
            }
            if (!result.optBoolean("hashes_verified", false)) {
                return ModelImportResult(false, modelId, null, "model hashes were not verified", validationJson)
            }

            val target = modelDir(context, modelId)
            val backup = File(context.cacheDir, "sift/model-old-${System.nanoTime()}")
            var movedOld = false
            try {
                if (target.exists()) {
                    if (!target.renameTo(backup)) {
                        throw IllegalStateException("cannot move previous model aside")
                    }
                    movedOld = true
                }
                if (!temp.renameTo(target)) {
                    throw IllegalStateException("cannot activate imported model")
                }
            } catch (e: Exception) {
                if (movedOld && !target.exists()) {
                    backup.renameTo(target)
                }
                return ModelImportResult(false, modelId, null, "model activation failed: ${e.message}")
            } finally {
                if (movedOld && backup.exists()) backup.deleteRecursively()
            }

            val state = JSONObject()
                .put("model_id", modelId)
                .put("model_dir", target.absolutePath)
                .put("revision", result.optString("revision"))
                .put("files", result.optInt("files"))
                .put("bytes", result.optLong("bytes"))
                .put("hashes_verified", true)
                .put("imported_at_ms", System.currentTimeMillis())
                .put("license_accepted_at_ms", ModelLicenseNotice.acceptedAt(context))
            File(context.cacheDir, "sift/model-import-state.json").writeText(state.toString())
            return ModelImportResult(
                true,
                modelId,
                target.absolutePath,
                "imported $modelId (${result.optLong("bytes")} bytes, ${result.optInt("files")} files)",
                validationJson,
            )
        } catch (e: Exception) {
            return ModelImportResult(false, modelId, null, "import failed: ${e.message}")
        } finally {
            if (temp.exists()) temp.deleteRecursively()
        }
    }
}
