package org.kfil.desktop

import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.toComposeImageBitmap
import java.awt.image.BufferedImage
import java.io.File
import java.util.concurrent.TimeUnit
import javax.imageio.ImageIO

object Thumbs {
    private val cache = object : LinkedHashMap<String, ImageBitmap?>(256, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, ImageBitmap?>?) = size > 400
    }
    private val dir by lazy { File(Platform.dataDir, "thumbs").apply { mkdirs() } }

    @Synchronized
    private fun cached(k: String) = if (cache.containsKey(k)) Result.success(cache[k]) else null

    @Synchronized
    private fun put(k: String, v: ImageBitmap?) { cache[k] = v }

    fun load(path: String, kind: String, duration: Double?): ImageBitmap? {
        cached(path)?.let { return it.getOrNull() }
        val img = runCatching {
            when (kind) {
                "image" -> image(path) ?: viaFfmpeg(path, null)
                "video" -> viaFfmpeg(path, (duration ?: 10.0) * 0.2)
                else -> null
            }
        }.getOrNull()
        put(path, img)
        return img
    }

    private fun scale(src: BufferedImage, max: Int = 360): BufferedImage {
        val r = minOf(max.toDouble() / src.width, max.toDouble() / src.height, 1.0)
        val w = (src.width * r).toInt().coerceAtLeast(1)
        val h = (src.height * r).toInt().coerceAtLeast(1)
        val out = BufferedImage(w, h, BufferedImage.TYPE_INT_RGB)
        val g = out.createGraphics()
        g.setRenderingHint(java.awt.RenderingHints.KEY_INTERPOLATION, java.awt.RenderingHints.VALUE_INTERPOLATION_BILINEAR)
        g.drawImage(src, 0, 0, w, h, null)
        g.dispose()
        return out
    }

    private fun image(path: String): ImageBitmap? {
        val f = File(path)
        ImageIO.createImageInputStream(f)?.use { input ->
            val readers = ImageIO.getImageReaders(input)
            if (!readers.hasNext()) return null
            val r = readers.next()
            try {
                r.input = input
                val w = r.getWidth(0)
                val h = r.getHeight(0)
                val p = r.defaultReadParam
                val sub = maxOf(1, minOf(w, h) / 720)
                p.setSourceSubsampling(sub, sub, 0, 0)
                return scale(r.read(0, p)).toComposeImageBitmap()
            } finally {
                r.dispose()
            }
        }
        return null
    }

    private fun viaFfmpeg(path: String, at: Double?): ImageBitmap? {
        val out = File(dir, Platform.key(path) + ".jpg")
        if (!out.exists()) {
            val args = mutableListOf(Platform.ffmpeg(), "-v", "error", "-y")
            if (at != null) args += listOf("-ss", String.format(java.util.Locale.US, "%.2f", at))
            args += listOf("-i", path, "-frames:v", "1", "-vf", "scale=360:-2", out.path)
            val p = ProcessBuilder(args).redirectErrorStream(true).start()
            p.inputStream.readAllBytes()
            if (!p.waitFor(30, TimeUnit.SECONDS)) p.destroyForcibly()
        }
        return if (out.exists()) ImageIO.read(out)?.toComposeImageBitmap() else null
    }
}
