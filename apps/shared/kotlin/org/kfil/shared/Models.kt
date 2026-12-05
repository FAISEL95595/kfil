package org.kfil.shared

import uniffi.kfil_ffi.checkModel
import java.io.File
import java.io.InputStream

const val MODELS_URL = "https://github.com/FAISEL95595/kfil/releases/download/models-v1"

data class ModelEntry(val id: String, val label: String, val path: String?, val sizeMb: Int)

class Models(dataDir: File, private val builtin: () -> String?) {
    val dir = File(dataDir, "models").apply { mkdirs() }
    private val custom = File(dir, "custom").apply { mkdirs() }
    val dino = File(dir, "dinov2-small.onnx")

    fun entries(): List<ModelEntry> {
        val out = mutableListOf(ModelEntry("builtin", L.modelBuiltin, builtin(), 14))
        out += ModelEntry("dinov2", L.modelAdvanced, dino.takeIf { it.exists() }?.path, 88)
        custom.listFiles { f -> f.name.endsWith(".onnx") }?.sortedBy { it.name }?.forEach {
            out += ModelEntry("custom:" + it.name, it.name, it.path, (it.length() / 1_000_000).toInt())
        }
        return out
    }

    fun defaultThreshold(id: String): Float {
        val p = pathFor(id) ?: return 0.9f
        val txt = runCatching { File("$p.json").readText() }.getOrNull() ?: return 0.9f
        return Regex("\"threshold\"\\s*:\\s*([0-9.]+)").find(txt)?.groupValues?.get(1)?.toFloatOrNull() ?: 0.9f
    }

    fun pathFor(id: String): String? = entries().firstOrNull { it.id == id }?.path ?: builtin()

    fun download(url: String, target: File, progress: (Float) -> Unit) {
        val tmp = File(target.path + ".part")
        val c = java.net.URL(url).openConnection() as java.net.HttpURLConnection
        c.instanceFollowRedirects = true
        c.connectTimeout = 20000
        c.readTimeout = 60000
        if (c.responseCode / 100 != 2) throw java.io.IOException("HTTP ${c.responseCode}")
        val total = c.contentLengthLong
        c.inputStream.use { inp ->
            tmp.outputStream().use { out ->
                val buf = ByteArray(1 shl 16)
                var got = 0L
                while (true) {
                    val n = inp.read(buf)
                    if (n < 0) break
                    out.write(buf, 0, n)
                    got += n
                    if (total > 0) progress((got.toFloat() / total).coerceAtMost(0.99f))
                }
            }
        }
        if (!tmp.renameTo(target)) throw java.io.IOException("rename failed")
    }

    fun downloadAdvanced(progress: (Float) -> Unit) {
        download("$MODELS_URL/dinov2-small.onnx.json", File(dino.path + ".json")) { }
        download("$MODELS_URL/dinov2-small.onnx", dino, progress)
    }

    fun importStream(name: String, input: InputStream): Result<String> {
        val clean = name.substringAfterLast('/').substringAfterLast('\\').replace(Regex("[^A-Za-z0-9._-]"), "_").let { if (it.endsWith(".onnx")) it else "$it.onnx" }
        val f = File(custom, clean)
        input.use { i -> f.outputStream().use { o -> i.copyTo(o) } }
        return verify(f)
    }

    fun importUrl(url: String, progress: (Float) -> Unit): Result<String> {
        val name = url.substringAfterLast('/').substringBefore('?').ifBlank { "model.onnx" }
        val clean = name.replace(Regex("[^A-Za-z0-9._-]"), "_").let { if (it.endsWith(".onnx")) it else "$it.onnx" }
        val f = File(custom, clean)
        return runCatching { download(url, f, progress) }.fold({ verify(f) }, { Result.failure(it) })
    }

    private fun verify(f: File): Result<String> {
        val c = checkModel(f.path)
        if (!c.ok) {
            f.delete()
            return Result.failure(IllegalArgumentException(c.error ?: "invalid model"))
        }
        return Result.success("custom:" + f.name)
    }

    fun remove(id: String) {
        if (id.startsWith("custom:")) File(custom, id.removePrefix("custom:")).let { it.delete(); File(it.path + ".json").delete() }
        if (id == "dinov2") { dino.delete(); File(dino.path + ".json").delete() }
    }
}
