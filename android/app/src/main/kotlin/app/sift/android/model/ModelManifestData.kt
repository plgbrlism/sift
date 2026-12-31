package app.sift.android.model

import java.io.File
import java.security.MessageDigest

data class ModelFileSpec(val name: String, val bytes: Long, val sha256: String)

object ModelManifestData {
    const val S2_ID = "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX"
    const val S0_ID = "RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX"
    const val S2_REVISION = "5ee5cc157edb6159c20e8d72b14a1a59feea3310"
    const val S0_REVISION = "2a4361b87cd76f8493625cc31f36031ee9d52110"

    val S2_FILES = listOf(
        ModelFileSpec("model_config.json", 179L, "b1eb12c6733f5bc7ca46370b604f65a2ace1e9a2c5f6c0028608cc4ebe3e39e3"),
        ModelFileSpec("open_clip_config.json", 725L, "e3b764439eccd2dcd77308978093f6b91cf0a7653606c9c2e758a43b375f7bb6"),
        ModelFileSpec("special_tokens_map.json", 588L, "2cdb3b8331a60c92fc1e55a13e9fd61fd2293c5a51275fdcccd62b780052530e"),
        ModelFileSpec("text.onnx", 1517435L, "c7046e2a3c4078fd0b10865f3063bfa8e89c0808de3bd2fcaf89ba0d0a2fe90f"),
        ModelFileSpec("text.onnx.data", 253755392L, "b0e6225b1a9e8b15b1abedcc430ebb369c9695831c9b0922acf9e83906e03e47"),
        ModelFileSpec("tokenizer.json", 3642035L, "43d4281659ce30b6aca2c7485944b3d73925bb7f87c7234daf3b6b094a6d618c"),
        ModelFileSpec("tokenizer_config.json", 736L, "39bae5313c2da6467866dee758e754d69f0e302a875027b142531cb9c51c7c28"),
        ModelFileSpec("visual.onnx", 2310022L, "8bb691c4085f8767c8237e324816a430f8264b5c2d4542ec2d9f88d701faa823"),
        ModelFileSpec("visual.onnx.data", 143589376L, "365f1b95476a0852aaf5b136432383ff9405eedc3deb5347c2b8398a3838f50c")
    )
    val S0_FILES = listOf(
        ModelFileSpec("model_config.json", 178L, "54c6bd22b4eff0224abc08a5eb299a8d69db12311cf69a34ffb725c14d0e41d4"),
        ModelFileSpec("open_clip_config.json", 725L, "43e7162c531e845155dbf47e8fef8fe5718b0eab3d6beefb8d615a2c55b4c1e5"),
        ModelFileSpec("special_tokens_map.json", 588L, "2cdb3b8331a60c92fc1e55a13e9fd61fd2293c5a51275fdcccd62b780052530e"),
        ModelFileSpec("text.onnx", 1471113L, "f073494cc3c1c383f5f8396572f97e7b73b5d6116657ebb71aba80b7fea0b171"),
        ModelFileSpec("text.onnx.data", 253755392L, "52f21c52cf421b2af19eea9f942ea8fac606c7d5e937929342c1acf3f40f3da8"),
        ModelFileSpec("tokenizer.json", 3642035L, "43d4281659ce30b6aca2c7485944b3d73925bb7f87c7234daf3b6b094a6d618c"),
        ModelFileSpec("tokenizer_config.json", 736L, "39bae5313c2da6467866dee758e754d69f0e302a875027b142531cb9c51c7c28"),
        ModelFileSpec("visual.onnx", 1216604L, "7f8232fa8fd99cbf6ff4c9da11a24c39c3ec4fe0af2ef9db2856f84c7335876e"),
        ModelFileSpec("visual.onnx.data", 45416448L, "0090fa77264217b1993ae9de50068f151f7efea2fc19412441605b22e12c6342")
    )

    fun files(modelId: String): List<ModelFileSpec> = when (modelId) {
        S0_ID -> S0_FILES
        else -> S2_FILES
    }

    fun validate(dir: File, modelId: String): String {
        val specs = files(modelId)
        val missing = specs.map { it.name }.filter { !File(dir, it).isFile }
        if (missing.isNotEmpty()) return "{\"ok\":false,\"error\":{\"message\":\"missing model files: ${missing.joinToString()}\"}}"
        var total = 0L
        for (spec in specs) {
            val file = File(dir, spec.name)
            if (file.length() != spec.bytes) return "{\"ok\":false,\"error\":{\"message\":\"size mismatch: ${spec.name}\"}}"
            val digest = MessageDigest.getInstance("SHA-256")
            file.inputStream().use { input ->
                val buf = ByteArray(128 * 1024)
                while (true) {
                    val n = input.read(buf)
                    if (n < 0) break
                    digest.update(buf, 0, n)
                }
            }
            val hex = digest.digest().joinToString("") { "%02x".format(it) }
            if (hex != spec.sha256) return "{\"ok\":false,\"error\":{\"message\":\"hash mismatch: ${spec.name}\"}}"
            total += spec.bytes
        }
        val revision = if (modelId == S0_ID) S0_REVISION else S2_REVISION
        return "{\"ok\":true,\"result\":{\"model_id\":\"$modelId\",\"revision\":\"$revision\",\"files\":${specs.size},\"bytes\":$total,\"hashes_verified\":true}}"
    }
}
