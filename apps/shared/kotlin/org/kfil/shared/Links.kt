package org.kfil.shared

import uniffi.kfil_ffi.FfiGroup
import uniffi.kfil_ffi.FfiLink
import uniffi.kfil_ffi.FfiMember
import kotlin.math.abs

object Links {
    fun ordered(g: FfiGroup): List<FfiMember> = g.members.sortedWith(compareByDescending<FfiMember> { it.keep }.thenBy { it.selected })

    fun forMember(g: FfiGroup, m: FfiMember): FfiLink? {
        val keeper = g.members.firstOrNull { it.keep }?.id
        val mine = g.links.filter { it.a == m.id || it.b == m.id }
        return mine.firstOrNull { keeper != null && (it.a == keeper || it.b == keeper) } ?: mine.maxByOrNull { it.score }
    }

    fun describe(l: FfiLink, m: FfiMember, g: FfiGroup? = null): String {
        val parts = mutableListOf(L.rel(l.rel))
        if (l.len > 0) {
            val mineStart = if (l.a == m.id) l.aStart else l.bStart
            val otherStart = if (l.a == m.id) l.bStart else l.aStart
            val other = if (l.a == m.id) l.b else l.a
            val keeper = g?.members?.firstOrNull { it.id == other }?.keep ?: true
            parts.add(
                if (mineStart < 1.0 && otherStart < 1.0) L.sharedFromStart(Fmt.time(l.len))
                else L.sharedAt(Fmt.time(l.len), Fmt.time(mineStart), Fmt.time(otherStart), keeper)
            )
        }
        if (l.speed > 0 && abs(l.speed - 1.0) >= 0.01) parts.add(L.speedText(Fmt.pct(abs(l.speed - 1.0))))
        if (l.orient.toInt() in 1..7) parts.add(L.rotated)
        return parts.joinToString(" · ")
    }

    fun startOf(l: FfiLink?, m: FfiMember): Double = when {
        l == null -> 0.0
        l.a == m.id -> l.aStart
        else -> l.bStart
    }
}
