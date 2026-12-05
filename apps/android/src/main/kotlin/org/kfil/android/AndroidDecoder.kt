package org.kfil.android

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.media.AudioFormat
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.os.Build
import uniffi.kfil_ffi.FfiAudioInfo
import uniffi.kfil_ffi.FfiDecoder
import uniffi.kfil_ffi.FfiFrames
import uniffi.kfil_ffi.FfiGray
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong

class AndroidDecoder(private val ctx: Context) : FfiDecoder {
    private class Job(val ex: MediaExtractor, val codec: MediaCodec, var channels: Int, var float: Boolean) {
        var inputDone = false
        var outputDone = false
    }

    private val jobs = ConcurrentHashMap<Long, Job>()
    private val ids = AtomicLong(1)

    override fun prefersImages(): Boolean = true

    override fun audioOpen(path: String): FfiAudioInfo? = runCatching {
        val ex = MediaExtractor()
        ex.setDataSource(path)
        val idx = (0 until ex.trackCount).firstOrNull { ex.getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true }
        if (idx == null) {
            ex.release()
            return null
        }
        ex.selectTrack(idx)
        val fmt = ex.getTrackFormat(idx)
        val mime = fmt.getString(MediaFormat.KEY_MIME)!!
        if (Build.VERSION.SDK_INT >= 24) fmt.setInteger(MediaFormat.KEY_PCM_ENCODING, AudioFormat.ENCODING_PCM_16BIT)
        val codec = MediaCodec.createDecoderByType(mime)
        codec.configure(fmt, null, null, 0)
        codec.start()
        val rate = fmt.getInteger(MediaFormat.KEY_SAMPLE_RATE)
        val ch = fmt.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
        val id = ids.getAndIncrement()
        jobs[id] = Job(ex, codec, ch, false)
        FfiAudioInfo(id.toULong(), rate.toUInt(), 1u)
    }.getOrNull()

    override fun audioRead(handle: ULong): ByteArray? {
        val j = jobs[handle.toLong()] ?: return null
        if (j.outputDone) return null
        val out = ByteArrayOutputStream(1 shl 16)
        val info = MediaCodec.BufferInfo()
        try {
            var spins = 0
            while (out.size() < (1 shl 16) && !j.outputDone && spins < 2000) {
                spins++
                if (!j.inputDone) {
                    val ii = j.codec.dequeueInputBuffer(5000)
                    if (ii >= 0) {
                        val buf = j.codec.getInputBuffer(ii)!!
                        val n = j.ex.readSampleData(buf, 0)
                        if (n < 0) {
                            j.codec.queueInputBuffer(ii, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            j.inputDone = true
                        } else {
                            j.codec.queueInputBuffer(ii, 0, n, j.ex.sampleTime, 0)
                            j.ex.advance()
                        }
                    }
                }
                val oi = j.codec.dequeueOutputBuffer(info, 5000)
                when {
                    oi >= 0 -> {
                        val buf = j.codec.getOutputBuffer(oi)!!
                        buf.position(info.offset)
                        buf.limit(info.offset + info.size)
                        mono(buf.slice().order(ByteOrder.nativeOrder()), j, out)
                        j.codec.releaseOutputBuffer(oi, false)
                        if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) j.outputDone = true
                    }
                    oi == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                        val f = j.codec.outputFormat
                        j.channels = f.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
                        if (Build.VERSION.SDK_INT >= 24 && f.containsKey(MediaFormat.KEY_PCM_ENCODING)) {
                            j.float = f.getInteger(MediaFormat.KEY_PCM_ENCODING) == AudioFormat.ENCODING_PCM_FLOAT
                        }
                    }
                }
            }
        } catch (e: Exception) {
            j.outputDone = true
        }
        return if (out.size() == 0) null else out.toByteArray()
    }

    private fun mono(buf: ByteBuffer, j: Job, out: ByteArrayOutputStream) {
        val ch = j.channels.coerceAtLeast(1)
        val bytesPer = if (j.float) 4 else 2
        val frames = buf.remaining() / (bytesPer * ch)
        val arr = ByteArray(frames * 2)
        for (f in 0 until frames) {
            var sum = 0f
            for (c in 0 until ch) {
                sum += if (j.float) buf.getFloat() * 32767f else buf.getShort().toFloat()
            }
            val v = (sum / ch).toInt().coerceIn(-32768, 32767)
            arr[2 * f] = (v and 0xff).toByte()
            arr[2 * f + 1] = ((v shr 8) and 0xff).toByte()
        }
        out.write(arr)
    }

    override fun audioClose(handle: ULong) {
        jobs.remove(handle.toLong())?.let {
            runCatching { it.codec.stop() }
            runCatching { it.codec.release() }
            runCatching { it.ex.release() }
        }
    }

    override fun videoFrames(path: String, step: Double, width: UInt, height: UInt, maxSeconds: Double): FfiFrames? {
        val r = MediaMetadataRetriever()
        return try {
            r.setDataSource(path)
            val durMs = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: return null
            val sw = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)?.toIntOrNull() ?: return null
            val sh = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)?.toIntOrNull() ?: return null
            val rot = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)?.toIntOrNull() ?: 0
            val (srcW, srcH) = if (rot == 90 || rot == 270) sh to sw else sw to sh
            val w = width.toInt()
            val h = height.toInt()
            val dur = minOf(durMs / 1000.0, maxSeconds)
            val n = (dur / step).toInt().coerceAtLeast(1)
            val out = ByteArray(n * w * h)
            var got = 0
            for (i in 0 until n) {
                val us = (i * step * 1_000_000).toLong()
                val bmp = if (Build.VERSION.SDK_INT >= 27) {
                    r.getScaledFrameAtTime(us, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, w, h)
                } else {
                    r.getFrameAtTime(us, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                } ?: continue
                gray(bmp, w, h, out, got * w * h)
                got++
            }
            if (got == 0) null else FfiFrames(step, width, height, srcW.toUInt(), srcH.toUInt(), durMs / 1000.0, out.copyOf(got * w * h))
        } catch (e: Exception) {
            null
        } finally {
            runCatching { r.release() }
        }
    }

    private fun gray(src: Bitmap, w: Int, h: Int, out: ByteArray, off: Int) {
        val conv = if (src.config == Bitmap.Config.ARGB_8888) src else src.copy(Bitmap.Config.ARGB_8888, false)
        val b = if (conv.width == w && conv.height == h) conv else Bitmap.createScaledBitmap(conv, w, h, true)
        val px = IntArray(w * h)
        b.getPixels(px, 0, w, 0, 0, w, h)
        for (i in px.indices) {
            val c = px[i]
            out[off + i] = (((c shr 16 and 0xff) * 299 + (c shr 8 and 0xff) * 587 + (c and 0xff) * 114) / 1000).toByte()
        }
        if (b !== conv) b.recycle()
        if (conv !== src) conv.recycle()
        src.recycle()
    }

    override fun imageGray(path: String, maxSide: UInt): FfiGray? = runCatching {
        val max = maxSide.toInt()
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, o)
        var sw = o.outWidth
        var sh = o.outHeight
        val bmp: Bitmap = if (sw > 0 && sh > 0) {
            var sample = 1
            while (minOf(sw, sh) / (sample * 2) >= max) sample *= 2
            BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample; inPreferredConfig = Bitmap.Config.ARGB_8888 }) ?: return null
        } else if (Build.VERSION.SDK_INT >= 28) {
            val src = ImageDecoder.createSource(File(path))
            ImageDecoder.decodeBitmap(src) { d, info, _ ->
                sw = info.size.width
                sh = info.size.height
                val r = maxOf(1, minOf(sw, sh) / max)
                d.setTargetSize((sw / r).coerceAtLeast(1), (sh / r).coerceAtLeast(1))
                d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            }
        } else return null
        val scale = minOf(1.0, max.toDouble() / maxOf(bmp.width, bmp.height))
        val w = (bmp.width * scale).toInt().coerceAtLeast(8)
        val h = (bmp.height * scale).toInt().coerceAtLeast(8)
        val out = ByteArray(w * h)
        gray(bmp, w, h, out, 0)
        FfiGray(w.toUInt(), h.toUInt(), sw.toUInt(), sh.toUInt(), out)
    }.getOrNull()
}
