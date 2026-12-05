package org.kfil.shared

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import uniffi.kfil_ffi.FfiGroup
import uniffi.kfil_ffi.FfiMember
import uniffi.kfil_ffi.FfiSeg
import uniffi.kfil_ffi.FfiSegMap
import uniffi.kfil_ffi.KfilEngine

interface AudioPlayer {
    fun play(path: String, at: Double)
    fun pause()
    fun resume()
    fun stop()
    fun seek(at: Double)
    fun position(): Double
    fun playing(): Boolean
    fun release()
}

data class Region(val start: Double, val end: Double, val level: Float)

data class PlayState(val file: Long? = null, val position: Double = 0.0, val playing: Boolean = false, val message: String? = null)

class CompareSession(private val engine: KfilEngine, group: FfiGroup, private val player: AudioPlayer) {
    val members: List<FfiMember> = Links.ordered(group).filter { it.kind == "audio" || it.kind == "video" }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val maps = mutableMapOf<Pair<Long, Long>, FfiSegMap?>()
    private val _version = MutableStateFlow(0)
    val version: StateFlow<Int> = _version
    private val _busy = MutableStateFlow(false)
    val busy: StateFlow<Boolean> = _busy
    private val _state = MutableStateFlow(PlayState())
    val state: StateFlow<PlayState> = _state
    var allMode = false
        private set
    var ref: Long = members.firstOrNull { it.keep }?.id ?: members.firstOrNull()?.id ?: 0L
        private set
    var other: Long = members.firstOrNull { it.id != ref }?.id ?: ref
        private set
    var skipSame = false
    var sync = true
    private var loop: Job? = null

    init {
        compute()
    }

    val usable: Boolean get() = members.size >= 2

    fun setAll(on: Boolean) {
        allMode = on
        compute()
    }

    fun setRef(id: Long) {
        if (id == ref) return
        if (other == id) other = ref
        ref = id
        compute()
    }

    private fun pairsNeeded(): List<Pair<Long, Long>> = if (allMode) {
        members.flatMapIndexed { i, a -> members.drop(i + 1).map { b -> a.id to b.id } }
    } else {
        members.filter { it.id != ref }.map { it.id to ref }
    }

    private fun compute() {
        val need = pairsNeeded().filter { !has(it.first, it.second) }
        _version.value++
        if (need.isEmpty()) return
        _busy.value = true
        scope.launch {
            for ((a, b) in need) {
                val m = runCatching { engine.segmentMap(a, b) }.getOrNull()
                synchronized(maps) { maps[a to b] = m }
                _version.value++
            }
            _busy.value = false
        }
    }

    private fun has(a: Long, b: Long) = synchronized(maps) { maps.containsKey(a to b) || maps.containsKey(b to a) }

    fun map(a: Long, b: Long): FfiSegMap? = synchronized(maps) {
        maps[a to b] ?: maps[b to a]?.let { m -> m.copy(segs = m.segs.map { FfiSeg(it.b0, it.b1, it.a0, it.a1) }, aLen = m.bLen, bLen = m.aLen, speed = if (m.speed > 0) 1 / m.speed else m.speed) }
    }

    fun duration(id: Long): Double {
        members.firstOrNull { it.id == id }?.duration?.let { if (it > 0) return it }
        val any = members.firstOrNull { it.id != id }?.id ?: return 0.0
        return map(id, any)?.aLen ?: 0.0
    }

    private fun covered(f: Long, g: Long): List<Pair<Double, Double>> = map(f, g)?.segs?.map { it.a0 to it.a1 } ?: emptyList()

    fun regions(f: Long): List<Region> {
        val d = duration(f)
        if (d <= 0) return emptyList()
        if (allMode) {
            val others = members.filter { it.id != f }
            if (others.isEmpty()) return emptyList()
            val points = sortedSetOf(0.0, d)
            val cov = others.map { covered(f, it.id) }
            cov.flatten().forEach { points.add(it.first.coerceIn(0.0, d)); points.add(it.second.coerceIn(0.0, d)) }
            val p = points.toList()
            return p.zipWithNext().map { (s, e) ->
                val mid = (s + e) / 2
                val n = cov.count { c -> c.any { mid >= it.first && mid < it.second } }
                Region(s, e, 1f - n.toFloat() / others.size)
            }.merge()
        }
        val target = if (f == ref) other else ref
        if (target == f) return listOf(Region(0.0, d, 0f))
        val c = covered(f, target)
        val points = sortedSetOf(0.0, d)
        c.forEach { points.add(it.first.coerceIn(0.0, d)); points.add(it.second.coerceIn(0.0, d)) }
        return points.toList().zipWithNext().map { (s, e) ->
            val mid = (s + e) / 2
            Region(s, e, if (c.any { mid >= it.first && mid < it.second }) 0f else 1f)
        }.merge()
    }

    private fun List<Region>.merge(): List<Region> {
        val out = mutableListOf<Region>()
        for (r in this) {
            if (r.end - r.start < 0.05) continue
            val last = out.lastOrNull()
            if (last != null && last.level == r.level && kotlin.math.abs(last.end - r.start) < 0.06) out[out.size - 1] = last.copy(end = r.end) else out.add(r)
        }
        return out
    }

    fun mapTime(from: Long, to: Long, t: Double): Double? {
        val m = map(from, to) ?: return null
        if (m.segs.isEmpty()) return null
        val seg = m.segs.firstOrNull { t >= it.a0 && t < it.a1 }
        if (seg != null) return seg.b0 + (t - seg.a0) * (seg.b1 - seg.b0) / (seg.a1 - seg.a0).coerceAtLeast(1e-6)
        val next = m.segs.indexOfFirst { it.a0 > t }
        val bLen = if (m.bLen > 0) m.bLen else Double.MAX_VALUE
        return when {
            next == 0 -> (m.segs[0].b0 - (m.segs[0].a0 - t)).coerceIn(0.0, m.segs[0].b0)
            next > 0 -> {
                val p = m.segs[next - 1]
                (p.b1 + (t - p.a1)).coerceIn(p.b1, m.segs[next].b0.coerceAtLeast(p.b1))
            }
            else -> {
                val l = m.segs.last()
                (l.b1 + (t - l.a1)).coerceIn(l.b1, bLen)
            }
        }
    }

    private fun nextDifferent(f: Long, t: Double): Double? =
        regions(f).firstOrNull { it.level > 0f && it.end > t + 0.2 }?.let { maxOf(t, it.start) }

    fun shared(a: Long, b: Long): Double {
        val m = map(a, b) ?: return 0.0
        val d = duration(a).takeIf { it > 0 } ?: return 0.0
        return (m.segs.sumOf { it.a1 - it.a0 } / d).coerceIn(0.0, 1.0)
    }

    fun ready(): Boolean = pairsNeeded().all { has(it.first, it.second) }

    fun paths(id: Long) = members.firstOrNull { it.id == id }?.path

    fun toggle(id: Long) {
        val st = _state.value
        when {
            st.file == id && st.playing -> { player.pause(); _state.value = st.copy(playing = false) }
            st.file == id -> { player.resume(); _state.value = st.copy(playing = true); watch() }
            else -> {
                val at = if (sync && st.file != null) mapTime(st.file, id, player.position()) ?: 0.0 else 0.0
                start(id, if (skipSame) nextDifferent(id, at) ?: at else at)
            }
        }
        if (id != ref) other = id
        _version.value++
    }

    fun seek(id: Long, at: Double) {
        if (_state.value.file == id) {
            player.seek(at)
            _state.value = _state.value.copy(position = at)
        } else {
            start(id, at)
        }
        if (id != ref) other = id
        _version.value++
    }

    fun jumpToNextDifference() {
        val st = _state.value
        val f = st.file ?: return
        val next = regions(f).firstOrNull { it.level > 0f && it.start > player.position() + 0.5 }
        if (next != null) seek(f, next.start) else _state.value = st.copy(message = L.noMoreDifferences)
    }

    private fun start(id: Long, at: Double) {
        val path = paths(id) ?: return
        player.play(path, at)
        _state.value = PlayState(id, at, true)
        watch()
    }

    fun stop() {
        player.stop()
        _state.value = PlayState()
    }

    private fun watch() {
        loop?.cancel()
        loop = scope.launch {
            while (isActive) {
                val st = _state.value
                val f = st.file ?: break
                val pos = player.position()
                val playing = player.playing()
                if (skipSame && playing && regions(f).any { it.level == 0f && pos >= it.start && pos < it.end - 0.3 }) {
                    val n = nextDifferent(f, pos)
                    if (n == null) {
                        player.pause()
                        _state.value = st.copy(position = pos, playing = false, message = L.noMoreDifferences)
                        continue
                    } else {
                        player.seek(n)
                    }
                }
                _state.value = st.copy(position = pos, playing = playing)
                delay(120)
            }
        }
    }

    fun close() {
        player.stop()
        player.release()
        scope.cancel()
    }
}
