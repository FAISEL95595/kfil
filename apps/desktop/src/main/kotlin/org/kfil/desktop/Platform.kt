package org.kfil.desktop

import java.awt.Desktop
import java.io.File
import java.security.MessageDigest
import java.text.SimpleDateFormat
import java.util.Date

object Platform {
    val os: String = System.getProperty("os.name").lowercase()
    val windows = os.contains("win")
    val mac = os.contains("mac")

    val dataDir: File by lazy {
        val home = System.getProperty("user.home")
        val d = when {
            windows -> File(System.getenv("APPDATA") ?: "$home\\AppData\\Roaming", "Kfil")
            mac -> File(home, "Library/Application Support/Kfil")
            else -> File(System.getenv("XDG_DATA_HOME") ?: "$home/.local/share", "kfil")
        }
        d.mkdirs()
        d
    }

    val ffmpegDir: String? by lazy {
        val res = System.getProperty("compose.application.resources.dir")?.let { File(it) }
        val exe = if (windows) "ffmpeg.exe" else "ffmpeg"
        res?.takeIf { File(it, exe).exists() }?.path
    }

    fun builtinModel(): String? {
        val name = "models/mobilenetv2-12.onnx"
        val res = System.getProperty("compose.application.resources.dir")
        return listOfNotNull(res?.let { File(it, name) }, File("resources/common/$name"), File("desktop/resources/common/$name"))
            .firstOrNull { it.exists() }?.path
    }

    fun ffmpeg(): String = ffmpegDir?.let { File(it, if (windows) "ffmpeg.exe" else "ffmpeg").path } ?: "ffmpeg"

    fun defaultRoots(): List<String> {
        val home = System.getProperty("user.home")
        val out = mutableListOf(home)
        if (windows) {
            val sys = (System.getenv("SystemDrive") ?: "C:").uppercase()
            File.listRoots().map { it.path }.filter { !it.uppercase().startsWith(sys) }.filter { File(it).canRead() }.forEach { out.add(it) }
        }
        return out
    }

    fun open(path: String) = runCatching { Desktop.getDesktop().open(File(path)) }

    fun reveal(path: String) = runCatching {
        when {
            windows -> ProcessBuilder("explorer.exe", "/select,", path).start()
            mac -> ProcessBuilder("open", "-R", path).start()
            else -> Desktop.getDesktop().open(File(path).parentFile)
        }
    }

    fun trash(path: String, batch: Long): Boolean {
        val f = File(path)
        if (!f.exists()) return true
        val d = runCatching { Desktop.getDesktop() }.getOrNull()
        if (d != null && d.isSupported(Desktop.Action.MOVE_TO_TRASH)) {
            if (runCatching { d.moveToTrash(f) }.getOrDefault(false)) return true
        }
        val q = File(dataDir, "quarantine/" + SimpleDateFormat("yyyyMMdd").format(Date()))
        val target = File(q, path.replace(':', '_').trimStart('/', '\\'))
        target.parentFile.mkdirs()
        val ok = f.renameTo(target) || runCatching { f.copyTo(target, overwrite = true); f.delete() }.getOrDefault(false)
        if (ok) org.kfil.shared.Quarantine.record(dataDir, batch, path, target.path)
        return ok
    }

    fun key(path: String): String {
        val md = MessageDigest.getInstance("SHA-1").digest(path.toByteArray())
        return md.joinToString("") { "%02x".format(it) }
    }
}
