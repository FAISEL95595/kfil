package org.kfil.desktop

import org.kfil.shared.AudioPlayer
import java.io.InputStream
import java.util.Locale
import javax.sound.sampled.AudioFormat
import javax.sound.sampled.AudioSystem
import javax.sound.sampled.SourceDataLine

class FfmpegPlayer : AudioPlayer {
    private val rate = 44100
    private var proc: Process? = null
    private var line: SourceDataLine? = null
    private var thread: Thread? = null
    @Volatile private var base = 0.0
    @Volatile private var consumed = 0L
    @Volatile private var active = false
    @Volatile private var path: String? = null
    @Volatile private var pausedAt: Double? = null
    private val fake = System.getenv("KFIL_FAKE_AUDIO") != null

    @Synchronized
    override fun play(path: String, at: Double) {
        halt()
        this.path = path
        base = at
        consumed = 0
        pausedAt = null
        val p = ProcessBuilder(Platform.ffmpeg(), "-v", "error", "-nostdin", "-ss", String.format(Locale.US, "%.3f", at), "-i", path, "-vn", "-ac", "2", "-ar", "$rate", "-f", "s16le", "-")
            .redirectError(ProcessBuilder.Redirect.DISCARD).start()
        proc = p
        val fmt = AudioFormat(rate.toFloat(), 16, 2, true, false)
        val l = if (fake) null else runCatching { AudioSystem.getSourceDataLine(fmt).apply { open(fmt, rate * 4 / 4); start() } }.getOrNull()
        line = l
        active = true
        thread = Thread {
            pump(p.inputStream, l)
            active = false
        }.apply { isDaemon = true; start() }
    }

    private fun pump(input: InputStream, l: SourceDataLine?) {
        val buf = ByteArray(8192)
        val t0 = System.nanoTime()
        try {
            while (active) {
                val n = input.read(buf)
                if (n <= 0) break
                if (l != null) {
                    l.write(buf, 0, n - n % 4)
                    consumed = l.longFramePosition
                } else {
                    consumed += (n / 4).toLong()
                    val ahead = consumed.toDouble() / rate - (System.nanoTime() - t0) / 1e9
                    if (ahead > 0) Thread.sleep((ahead * 1000).toLong())
                }
            }
            if (l != null && active) {
                l.drain()
                consumed = l.longFramePosition
            }
        } catch (_: Exception) {
        }
    }

    private fun halt() {
        active = false
        proc?.destroyForcibly()
        proc = null
        line?.let { runCatching { it.stop(); it.flush(); it.close() } }
        line = null
        thread?.join(500)
        thread = null
    }

    override fun pause() {
        val pos = position()
        synchronized(this) { halt() }
        pausedAt = pos
    }

    override fun resume() {
        val p = path ?: return
        play(p, pausedAt ?: base)
    }

    override fun stop() {
        synchronized(this) { halt() }
        path = null
        pausedAt = null
    }

    override fun seek(at: Double) {
        val p = path ?: return
        if (pausedAt != null) {
            pausedAt = at
            base = at
            consumed = 0
        } else {
            play(p, at)
        }
    }

    override fun position(): Double = pausedAt ?: (base + (line?.longFramePosition ?: consumed).toDouble() / rate)

    override fun playing(): Boolean = active && pausedAt == null

    override fun release() = stop()
}
