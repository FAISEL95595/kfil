package org.kfil.android

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import org.kfil.shared.AudioPlayer
import java.io.File

class ExoAudio(ctx: Context) : AudioPlayer {
    private val main = Handler(Looper.getMainLooper())
    private val p: ExoPlayer = ExoPlayer.Builder(ctx.applicationContext).build()
    private var current: String? = null
    @Volatile private var pos = 0.0
    @Volatile private var isPlaying = false
    private val tick = object : Runnable {
        override fun run() {
            pos = p.currentPosition / 1000.0
            isPlaying = p.isPlaying || (p.playWhenReady && p.playbackState == Player.STATE_BUFFERING)
            main.postDelayed(this, 100)
        }
    }

    init {
        main.post(tick)
    }

    private fun ui(f: () -> Unit) = if (Looper.myLooper() == Looper.getMainLooper()) f() else { main.post(f); Unit }

    override fun play(path: String, at: Double) {
        pos = at
        isPlaying = true
        ui {
            if (current != path) {
                p.setMediaItem(MediaItem.fromUri(Uri.fromFile(File(path))))
                p.prepare()
                current = path
            }
            p.seekTo((at * 1000).toLong())
            p.play()
        }
    }

    override fun pause() {
        isPlaying = false
        ui { p.pause() }
    }

    override fun resume() {
        isPlaying = true
        ui { p.play() }
    }

    override fun stop() {
        isPlaying = false
        ui {
            p.stop()
            current = null
        }
    }

    override fun seek(at: Double) {
        pos = at
        ui { p.seekTo((at * 1000).toLong()) }
    }

    override fun position(): Double = pos

    override fun playing(): Boolean = isPlaying

    override fun release() {
        ui {
            main.removeCallbacks(tick)
            p.release()
        }
    }
}
