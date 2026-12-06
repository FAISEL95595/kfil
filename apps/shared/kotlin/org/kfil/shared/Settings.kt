package org.kfil.shared

import java.io.File
import java.util.Properties

data class Settings(
    val roots: List<String> = emptyList(),
    val level: String = "",
    val images: Boolean = true,
    val audio: Boolean = true,
    val video: Boolean = true,
    val other: Boolean = true,
    val skipSystem: Boolean = true,
    val hidden: Boolean = false,
    val threads: Int = 0,
    val onlyCharging: Boolean = false,
    val partial: Boolean = true,
    val similar: Boolean = true,
    val preferred: String = "",
    val language: String = "",
    val model: String = "builtin",
    val similarThreshold: Float = 0f,
    val theme: String = "",
) {
    fun save(f: File) {
        val p = Properties()
        p["roots"] = roots.joinToString("\n")
        p["level"] = level
        p["images"] = images.toString()
        p["audio"] = audio.toString()
        p["video"] = video.toString()
        p["other"] = other.toString()
        p["skipSystem"] = skipSystem.toString()
        p["hidden"] = hidden.toString()
        p["threads"] = threads.toString()
        p["onlyCharging"] = onlyCharging.toString()
        p["partial"] = partial.toString()
        p["similar"] = similar.toString()
        p["preferred"] = preferred
        p["language"] = language
        p["model"] = model
        p["similarThreshold"] = similarThreshold.toString()
        p["theme"] = theme
        f.parentFile?.mkdirs()
        val tmp = File(f.path + ".tmp")
        tmp.outputStream().use { p.store(it, null) }
        tmp.renameTo(f)
    }

    companion object {
        fun load(f: File, defaults: Settings): Settings {
            if (!f.exists()) return defaults
            val p = Properties()
            runCatching { f.inputStream().use { p.load(it) } }.onFailure { return defaults }
            fun b(k: String, d: Boolean) = p.getProperty(k)?.toBooleanStrictOrNull() ?: d
            return Settings(
                roots = p.getProperty("roots")?.split("\n")?.filter { it.isNotBlank() } ?: defaults.roots,
                level = p.getProperty("level") ?: defaults.level,
                images = b("images", defaults.images),
                audio = b("audio", defaults.audio),
                video = b("video", defaults.video),
                other = b("other", defaults.other),
                skipSystem = b("skipSystem", defaults.skipSystem),
                hidden = b("hidden", defaults.hidden),
                threads = p.getProperty("threads")?.toIntOrNull() ?: defaults.threads,
                onlyCharging = b("onlyCharging", defaults.onlyCharging),
                partial = b("partial", defaults.partial),
                similar = b("similar", defaults.similar),
                preferred = p.getProperty("preferred") ?: defaults.preferred,
                language = p.getProperty("language") ?: defaults.language,
                model = p.getProperty("model") ?: defaults.model,
                similarThreshold = p.getProperty("similarThreshold")?.toFloatOrNull() ?: defaults.similarThreshold,
                theme = p.getProperty("theme") ?: defaults.theme,
            )
        }
    }
}
