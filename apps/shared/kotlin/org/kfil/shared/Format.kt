package org.kfil.shared

import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToLong

object Fmt {
    fun iso(s: String): String = "\u2068$s\u2069"

    fun bytes(b: Long): String = iso(rawBytes(b))

    private fun rawBytes(b: Long): String {
        val a = abs(b).toDouble()
        val (v, u) = when {
            a >= 1e12 -> a / 1e12 to "TB"
            a >= 1e9 -> a / 1e9 to "GB"
            a >= 1e6 -> a / 1e6 to "MB"
            a >= 1e3 -> a / 1e3 to "KB"
            else -> a to "B"
        }
        return String.format(Locale.US, if (v >= 100 || u == "B") "%.0f %s" else "%.1f %s", v, u)
    }

    fun time(seconds: Double): String = iso(rawTime(seconds))

    private fun rawTime(seconds: Double): String {
        val s = seconds.roundToLong().coerceAtLeast(0)
        val h = s / 3600
        val m = (s % 3600) / 60
        val sec = s % 60
        return if (h > 0) String.format(Locale.US, "%d:%02d:%02d", h, m, sec) else String.format(Locale.US, "%d:%02d", m, sec)
    }

    fun span(seconds: Double): String {
        val s = seconds.roundToLong()
        return when {
            s < 90 -> if (L.he) "$s שניות" else "$s s"
            s < 5400 -> if (L.he) "${(s + 30) / 60} דקות" else "${(s + 30) / 60} min"
            else -> String.format(Locale.US, if (L.he) "%.1f שעות" else "%.1f h", s / 3600.0)
        }
    }

    fun pct(x: Double): String = iso(String.format(Locale.US, "%.1f%%", x * 100))

    fun dims(w: Long?, h: Long?): String? = if (w != null && h != null && w > 0 && h > 0) iso("${w}×$h") else null

    fun num(n: Number): String = iso(n.toString())

    fun name(path: String): String = path.substringAfterLast('/').substringAfterLast('\\')

    fun dir(path: String): String {
        val i = maxOf(path.lastIndexOf('/'), path.lastIndexOf('\\'))
        return if (i > 0) path.substring(0, i) else path
    }
}
