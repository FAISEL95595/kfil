package org.kfil.shared

import java.io.File

object Quarantine {
    private fun log(dataDir: File) = File(dataDir, "quarantine.tsv")

    @Synchronized
    fun record(dataDir: File, batch: Long, original: String, moved: String) {
        log(dataDir).appendText("$batch\t$original\t$moved\n")
    }

    private fun entries(dataDir: File): List<Triple<Long, String, String>> {
        val f = log(dataDir)
        if (!f.exists()) return emptyList()
        return f.readLines().mapNotNull { l ->
            val p = l.split('\t')
            if (p.size == 3) p[0].toLongOrNull()?.let { Triple(it, p[1], p[2]) } else null
        }.filter { File(it.third).exists() }
    }

    fun lastBatch(dataDir: File): Long? = entries(dataDir).maxOfOrNull { it.first }

    @Synchronized
    fun restore(dataDir: File, batch: Long): Int {
        val all = entries(dataDir)
        var n = 0
        for ((b, orig, moved) in all.filter { it.first == batch }) {
            val o = File(orig)
            if (o.exists()) continue
            o.parentFile?.mkdirs()
            if (File(moved).renameTo(o) || runCatching { File(moved).copyTo(o); File(moved).delete() }.getOrDefault(false)) n++
        }
        rewrite(dataDir, entries(dataDir))
        return n
    }

    fun stats(dataDir: File): Pair<Int, Long> {
        val e = entries(dataDir)
        return e.size to e.sumOf { File(it.third).length() }
    }

    @Synchronized
    fun empty(dataDir: File): Int {
        val e = entries(dataDir)
        var n = 0
        for ((_, _, moved) in e) if (File(moved).delete()) n++
        rewrite(dataDir, entries(dataDir))
        return n
    }

    private fun rewrite(dataDir: File, e: List<Triple<Long, String, String>>) {
        log(dataDir).writeText(e.joinToString("") { "${it.first}\t${it.second}\t${it.third}\n" })
    }
}
