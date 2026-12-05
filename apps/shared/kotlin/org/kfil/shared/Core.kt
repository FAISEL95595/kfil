package org.kfil.shared

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import uniffi.kfil_ffi.FfiBench
import uniffi.kfil_ffi.FfiDecoder
import uniffi.kfil_ffi.FfiDevice
import uniffi.kfil_ffi.FfiEstimate
import uniffi.kfil_ffi.FfiGroup
import uniffi.kfil_ffi.FfiGroupOptions
import uniffi.kfil_ffi.FfiLevel
import uniffi.kfil_ffi.FfiRules
import uniffi.kfil_ffi.FfiStatus
import uniffi.kfil_ffi.FfiSummary
import uniffi.kfil_ffi.KfilEngine
import uniffi.kfil_ffi.benchmark
import uniffi.kfil_ffi.recommend
import java.io.File

data class GroupView(val group: FfiGroup, val selected: Set<Long>)

const val MODEL_URL = "https://github.com/FAISEL95595/kfil/releases/download/models-v1/mobilenetv2-12.onnx"

class Core(val dataDir: File, decoder: FfiDecoder?, ffmpegDir: String?) {
    val engine: KfilEngine = KfilEngine(File(dataDir, "kfil.db").path, decoder, ffmpegDir)
    private val settingsFile = File(dataDir, "settings.properties")
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private var poller: Job? = null

    private val _status = MutableStateFlow(engine.status())
    val status: StateFlow<FfiStatus> = _status
    private val _settings = MutableStateFlow(Settings())
    val settings: StateFlow<Settings> = _settings
    private val _summary = MutableStateFlow<FfiSummary?>(null)
    val summary: StateFlow<FfiSummary?> = _summary
    private val _groups = MutableStateFlow<List<GroupView>>(emptyList())
    val groups: StateFlow<List<GroupView>> = _groups
    private val _estimates = MutableStateFlow<List<FfiEstimate>>(emptyList())
    val estimates: StateFlow<List<FfiEstimate>> = _estimates
    private val _recommended = MutableStateFlow<String?>(null)
    val recommended: StateFlow<String?> = _recommended
    var kindFilter: String? = null
        private set
    var device: FfiDevice = FfiDevice(Runtime.getRuntime().availableProcessors().toUInt(), 0u, 0u, false, false, false)
    private var bench: FfiBench? = null

    fun loadSettings(defaults: Settings) {
        val s = Settings.load(settingsFile, defaults)
        _settings.value = s
        applyLanguage(s)
    }

    fun updateSettings(f: (Settings) -> Settings) {
        val s = f(_settings.value)
        _settings.value = s
        applyLanguage(s)
        scope.launch { s.save(settingsFile) }
    }

    private fun applyLanguage(s: Settings) {
        when (s.language) {
            "he" -> L.he = true
            "en" -> L.he = false
        }
    }

    fun options(s: Settings = _settings.value) = FfiGroupOptions(listOfNotNull(s.preferred.ifBlank { null }), s.partial, s.similar)

    fun levelOf(s: Settings): FfiLevel = when (s.level.ifBlank { _recommended.value ?: "Normal" }) {
        "Basic" -> FfiLevel.BASIC
        "Full" -> FfiLevel.FULL
        else -> FfiLevel.NORMAL
    }

    val modelFile = File(dataDir, "models/mobilenetv2-12.onnx")
    private val _model = MutableStateFlow(if (modelFile.exists()) 1f else -1f)
    val model: StateFlow<Float> = _model

    fun downloadModel() {
        if (_model.value in 0f..0.999f) return
        _model.value = 0f
        scope.launch(Dispatchers.IO) {
            val ok = runCatching {
                modelFile.parentFile?.mkdirs()
                val tmp = File(modelFile.path + ".part")
                val c = java.net.URL(MODEL_URL).openConnection() as java.net.HttpURLConnection
                c.instanceFollowRedirects = true
                c.connectTimeout = 20000
                c.readTimeout = 30000
                val total = c.contentLengthLong.takeIf { it > 0 } ?: 13964571L
                c.inputStream.use { inp ->
                    tmp.outputStream().use { out ->
                        val buf = ByteArray(1 shl 16)
                        var got = 0L
                        while (true) {
                            val n = inp.read(buf)
                            if (n < 0) break
                            out.write(buf, 0, n)
                            got += n
                            _model.value = (got.toFloat() / total).coerceAtMost(0.99f)
                        }
                    }
                }
                tmp.renameTo(modelFile)
            }.getOrDefault(false)
            _model.value = if (ok && modelFile.exists()) 1f else -1f
        }
    }

    fun start() {
        val s = _settings.value
        val rules = FfiRules(s.roots, emptyList(), s.skipSystem, !s.hidden, s.skipSystem, 1uL, s.images, s.audio, s.video, s.other)
        engine.start(rules, levelOf(s), s.threads.toUInt(), options(s), modelFile.path.takeIf { modelFile.exists() })
        watch()
    }

    fun pause() { engine.pause(); _status.value = engine.status() }
    fun resume() { engine.resume(); _status.value = engine.status() }
    fun cancel() { engine.cancel(); _status.value = engine.status() }
    fun setThreads(n: Int) = engine.setThreads(n.toUInt())

    fun running(): Boolean {
        val st = engine.status()
        _status.value = st
        return st.state == "running" || st.state == "paused"
    }

    fun watch() {
        if (poller?.isActive == true) return
        poller = scope.launch {
            while (isActive) {
                val st = engine.status()
                _status.value = st
                if (st.state != "running" && st.state != "paused") {
                    if (st.state == "done") {
                        refresh()
                        estimate()
                    }
                    break
                }
                delay(500)
            }
        }
    }

    fun refresh() {
        scope.launch {
            runCatching { engine.refreshGroups(options()) }.onSuccess {
                _summary.value = it
                loadPage()
            }
        }
    }

    fun setKind(k: String?) {
        kindFilter = k
        scope.launch { loadPage() }
    }

    private fun loadPage() {
        val list = engine.groupsPage(kindFilter, 0u, 5000u)
        _groups.value = list.map { g -> GroupView(g, g.members.filter { it.selected }.map { it.id }.toSet()) }
    }

    fun toggle(groupId: Long, memberId: Long) {
        _groups.value = _groups.value.map { gv ->
            if (gv.group.id != groupId) gv else {
                val sel = if (memberId in gv.selected) gv.selected - memberId else gv.selected + memberId
                if (sel.size >= gv.group.members.size) gv else gv.copy(selected = sel)
            }
        }
    }

    fun selectSuggested(on: Boolean) {
        _groups.value = _groups.value.map { gv ->
            gv.copy(selected = if (on) gv.group.members.filter { it.selected }.map { it.id }.toSet() else emptySet())
        }
    }

    fun selectedPaths(): List<Pair<Long, String>> =
        _groups.value.flatMap { gv -> gv.group.members.filter { it.id in gv.selected }.map { it.id to it.path } }

    fun selectedBytes(): Long = _groups.value.sumOf { gv -> gv.group.members.filter { it.id in gv.selected }.sumOf { it.size } }

    fun removed(ids: List<Long>) {
        if (ids.isEmpty()) return
        engine.removeFiles(ids)
        val set = ids.toSet()
        _groups.value = _groups.value.mapNotNull { gv ->
            val members = gv.group.members.filter { it.id !in set }
            if (members.size < 2) null else gv.copy(
                group = gv.group.copy(members = members, links = gv.group.links.filter { it.a !in set && it.b !in set }),
                selected = gv.selected - set,
            )
        }.filter { it.group.links.isNotEmpty() }
        scope.launch {
            runCatching { engine.refreshGroups(options()) }.onSuccess { sm ->
                _summary.value = sm
                val keep = _groups.value.associate { it.group.id to it.selected }
                loadPage()
                _groups.value = _groups.value.map { gv -> keep[gv.group.id]?.let { sel -> gv.copy(selected = sel.filter { id -> gv.group.members.any { it.id == id } }.toSet()) } ?: gv }
            }
        }
    }

    fun estimate() {
        scope.launch {
            val b = bench ?: benchmark().also { bench = it }
            runCatching {
                val threads = _settings.value.threads.takeIf { it > 0 } ?: device.cores.toInt()
                val est = engine.estimate(device, b, threads.toUInt())
                _estimates.value = est
                _recommended.value = recommend(est, device).name.lowercase().replaceFirstChar { it.uppercase() }
            }
        }
    }
}
