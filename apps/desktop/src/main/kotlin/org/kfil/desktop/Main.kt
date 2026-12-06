package org.kfil.desktop

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Tray
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.application
import androidx.compose.ui.window.isTraySupported
import androidx.compose.ui.window.rememberTrayState
import androidx.compose.ui.window.rememberWindowState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.kfil.shared.Core
import org.kfil.shared.Fmt
import org.kfil.shared.GroupView
import org.kfil.shared.L
import org.kfil.shared.Links
import org.kfil.shared.Settings
import uniffi.kfil_ffi.FfiGroup
import uniffi.kfil_ffi.FfiMember
import javax.swing.JFileChooser
import javax.swing.UIManager

fun main(args: Array<String>) {
    if (args.contains("--selftest")) {
        val c = Core(java.io.File(System.getProperty("java.io.tmpdir"), "kfil-selftest").apply { mkdirs() }, null, Platform.ffmpegDir) { Platform.builtinModel() }
        val model = Platform.builtinModel()
        val check = model?.let { uniffi.kfil_ffi.checkModel(it) }
        println("KFIL-SELFTEST engine=${uniffi.kfil_ffi.engineVersion()} state=${c.engine.status().state} video=${c.engine.hasVideoDecoder()} model=${model != null} modelOk=${check?.ok}")
        kotlin.system.exitProcess(if (model != null && check?.ok == true) 0 else 3)
    }
    runCatching { UIManager.setLookAndFeel(UIManager.getSystemLookAndFeelClassName()) }
    val core = Core(Platform.dataDir, null, Platform.ffmpegDir) { Platform.builtinModel() }
    core.loadSettings(Settings(roots = Platform.defaultRoots()))
    core.estimate()
    core.refresh()
    application {
        var visible by remember { mutableStateOf(true) }
        val status by core.status.collectAsState()
        val tray = rememberTrayState()
        val running = status.state == "running" || status.state == "paused"
        if (isTraySupported) Tray(
            icon = AppIcon,
            state = tray,
            tooltip = L.appName + " - " + L.state(status.state),
            onAction = { visible = true },
            menu = {
                Item(L.appName, onClick = { visible = true })
                if (status.state == "running") Item(L.pause, onClick = { core.pause() })
                if (status.state == "paused") Item(L.resume, onClick = { core.resume() })
                Item(if (L.he) "יציאה" else "Exit", onClick = { core.cancel(); exitApplication() })
            },
        )
        Window(
            onCloseRequest = { if (running && isTraySupported) visible = false else { core.cancel(); exitApplication() } },
            visible = visible,
            title = L.appName,
            icon = AppIcon,
            state = rememberWindowState(size = DpSize(1360.dp, 860.dp)),
        ) {
            val st by core.settings.collectAsState()
            val sysDark = androidx.compose.foundation.isSystemInDarkTheme()
            val dark = when (st.theme) {
                "dark" -> true
                "light" -> false
                else -> sysDark
            }
            LaunchedEffect(dark) { Platform.darkTitleBar(window, dark) }
            App(core)
        }
    }
}

@Composable
fun App(core: Core) {
    val settings by core.settings.collectAsState()
    val system = androidx.compose.foundation.isSystemInDarkTheme()
    val dark = when (settings.theme) {
        "dark" -> true
        "light" -> false
        else -> system
    }
    MaterialTheme(colorScheme = if (dark) darkColorScheme() else lightColorScheme()) {
        CompositionLocalProvider(LocalLayoutDirection provides if (L.he) LayoutDirection.Rtl else LayoutDirection.Ltr) {
            Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                Column(Modifier.fillMaxSize()) {
                    TopBar(core)
                    HorizontalDivider()
                    Row(Modifier.fillMaxSize()) {
                        SidePanel(core, settings, Modifier.width(330.dp).fillMaxHeight())
                        VerticalLine()
                        var current by remember { mutableStateOf<Long?>(null) }
                        val groups by core.groups.collectAsState()
                        LaunchedEffect(groups) {
                            if (groups.isNotEmpty() && groups.none { it.group.id == current }) current = groups.first().group.id
                        }
                        GroupList(core, current, { current = it }, Modifier.weight(1f).fillMaxHeight())
                        VerticalLine()
                        GroupDetail(core, current, Modifier.weight(1.35f).fillMaxHeight())
                    }
                }
            }
        }
    }
}

@Composable
fun VerticalLine() = Box(Modifier.width(1.dp).fillMaxHeight().background(MaterialTheme.colorScheme.outlineVariant))

@Composable
fun TopBar(core: Core) {
    val s by core.status.collectAsState()
    val settings by core.settings.collectAsState()
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(L.appName, fontSize = 22.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.width(24.dp))
        Column(Modifier.weight(1f)) {
            val line = buildString {
                append(L.state(s.state))
                if (s.state == "running" || s.state == "paused") {
                    append(" · ").append(L.phase(s.phase)).append(" " + Fmt.iso("(${s.phaseIndex + 1u}/${s.phases})"))
                    if (s.total > 0u) append(" · " + Fmt.iso("${s.done}/${s.total}"))
                    s.etaS?.let { append(" · ${L.eta} ${Fmt.span(it)}") }
                } else if (s.state == "done") {
                    append(" · ${s.files} ${L.files} · ${s.groups} ${L.groups} · ${L.elapsed} ${Fmt.span(s.elapsedS)}")
                }
                s.error?.let { append(" · ").append(it) }
            }
            Text(line, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (s.state == "running" || s.state == "paused") {
                val frac = if (s.total > 0u) s.done.toFloat() / s.total.toFloat() else 0f
                val overall = (s.phaseIndex.toFloat() + frac) / s.phases.toFloat()
                LinearProgressIndicator(progress = { overall }, modifier = Modifier.fillMaxWidth().padding(top = 4.dp))
                if (s.current.isNotEmpty()) Text(s.current, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Spacer(Modifier.width(16.dp))
        when (s.state) {
            "running" -> {
                OutlinedButton(onClick = { core.pause() }) { Text(L.pause) }
                Spacer(Modifier.width(8.dp))
                OutlinedButton(onClick = { core.cancel() }) { Text(L.stop) }
            }
            "paused" -> {
                Button(onClick = { core.resume() }) { Text(L.resume) }
                Spacer(Modifier.width(8.dp))
                OutlinedButton(onClick = { core.cancel() }) { Text(L.stop) }
            }
            else -> Button(onClick = { core.start() }, enabled = settings.roots.isNotEmpty()) { Text(if (s.state == "done") L.rescan else L.start) }
        }
        Spacer(Modifier.width(8.dp))
        TextButton(onClick = { core.updateSettings { it.copy(language = if (L.he) "en" else "he") } }) { Text(L.language) }
    }
}

@Composable
fun SectionTitle(t: String) = Text(t, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(top = 14.dp, bottom = 6.dp))

@Composable
fun SwitchRow(label: String, value: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f), fontSize = 14.sp)
        Switch(checked = value, onCheckedChange = onChange, enabled = enabled)
    }
}

@Composable
fun SidePanel(core: Core, s: Settings, modifier: Modifier) {
    val status by core.status.collectAsState()
    val est by core.estimates.collectAsState()
    val rec by core.recommended.collectAsState()
    val locked = status.state == "running" || status.state == "paused"
    Column(modifier.verticalScroll(rememberScrollState()).padding(16.dp)) {
        SectionTitle(L.folders)
        s.roots.forEach { r ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(r, Modifier.weight(1f), fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, style = androidx.compose.ui.text.TextStyle(textDirection = androidx.compose.ui.text.style.TextDirection.Content))
                TextButton(onClick = { core.updateSettings { it.copy(roots = it.roots - r) } }, enabled = !locked) { Text(L.remove) }
            }
        }
        OutlinedButton(onClick = {
            pickFolder()?.let { p -> core.updateSettings { it.copy(roots = (it.roots + p).distinct()) } }
        }, enabled = !locked) { Text(L.addFolder) }

        SectionTitle(L.kinds)
        SwitchRow(L.kind("image"), s.images, !locked) { v -> core.updateSettings { it.copy(images = v) } }
        SwitchRow(L.kind("audio"), s.audio, !locked) { v -> core.updateSettings { it.copy(audio = v) } }
        SwitchRow(L.kind("video"), s.video, !locked) { v -> core.updateSettings { it.copy(video = v) } }
        SwitchRow(L.kind("other"), s.other, !locked) { v -> core.updateSettings { it.copy(other = v) } }

        SectionTitle(L.level)
        val chosen = s.level.ifBlank { rec ?: "Normal" }
        listOf("Basic", "Normal", "Full").forEach { l ->
            val e = est.firstOrNull { it.level.name.equals(l, true) }
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable(enabled = !locked) { core.updateSettings { it.copy(level = l) } }.padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
                RadioButton(selected = chosen == l, onClick = { core.updateSettings { it.copy(level = l) } }, enabled = !locked)
                Column(Modifier.weight(1f)) {
                    Text(L.levelName(l) + if (rec == l) " · ${L.recommended}" else "", fontSize = 14.sp)
                    Text(L.levelInfo(l) + (e?.takeIf { it.seconds >= 1.0 }?.let { " · ${L.estimate} ${Fmt.span(it.seconds)}" } ?: ""), fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        }

        if (chosen == "Full") ModelSection(core, s, locked)

        SectionTitle(L.settings)
        Text(L.theme, fontSize = 14.sp)
        org.kfil.shared.ThemePicker(core, s.theme)
        SwitchRow(L.skipSystem, s.skipSystem, !locked) { v -> core.updateSettings { it.copy(skipSystem = v) } }
        SwitchRow(L.hidden, s.hidden, !locked) { v -> core.updateSettings { it.copy(hidden = v) } }
        SwitchRow(L.partial, s.partial) { v -> core.updateSettings { it.copy(partial = v) }; core.refresh() }
        SwitchRow(L.similar, s.similar) { v -> core.updateSettings { it.copy(similar = v) }; core.refresh() }
        val cores = Runtime.getRuntime().availableProcessors()
        val th = if (s.threads <= 0) cores else s.threads
        Text("${L.threads}: $th / $cores", fontSize = 14.sp, modifier = Modifier.padding(top = 8.dp))
        Slider(value = th.toFloat(), onValueChange = { v ->
            val n = v.toInt().coerceIn(1, cores)
            core.updateSettings { it.copy(threads = n) }
            core.setThreads(n)
        }, valueRange = 1f..cores.toFloat(), steps = (cores - 2).coerceAtLeast(0))
        Text(L.preferred, fontSize = 14.sp, modifier = Modifier.padding(top = 8.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(s.preferred.ifBlank { L.none }, Modifier.weight(1f), fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            TextButton(onClick = { pickFolder()?.let { p -> core.updateSettings { it.copy(preferred = p) }; core.refresh() } }) { Text(L.addFolder) }
            if (s.preferred.isNotBlank()) TextButton(onClick = { core.updateSettings { it.copy(preferred = "") }; core.refresh() }) { Text(L.remove) }
        }
        var q by remember { mutableStateOf(org.kfil.shared.Quarantine.stats(Platform.dataDir)) }
        if (q.first > 0) {
            SectionTitle(L.quarantine)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("${q.first} ${L.files} · ${Fmt.bytes(q.second)}", Modifier.weight(1f), fontSize = 13.sp)
                TextButton(onClick = { org.kfil.shared.Quarantine.empty(Platform.dataDir); q = org.kfil.shared.Quarantine.stats(Platform.dataDir) }) { Text(L.emptyIt) }
            }
        }
        if (!core.engine.hasVideoDecoder()) {
            Text(L.noVideoDecoder, fontSize = 12.sp, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(top = 12.dp))
        }
    }
}

fun pickFolder(): String? {
    val ch = JFileChooser()
    ch.fileSelectionMode = JFileChooser.DIRECTORIES_ONLY
    return if (ch.showOpenDialog(null) == JFileChooser.APPROVE_OPTION) ch.selectedFile?.path else null
}

@Composable
fun GroupList(core: Core, current: Long?, onPick: (Long) -> Unit, modifier: Modifier) {
    val groups by core.groups.collectAsState()
    val summary by core.summary.collectAsState()
    var kind by remember { mutableStateOf(core.kindFilter) }
    Column(modifier.padding(12.dp)) {
        summary?.let { sm ->
            Text("${L.results}: ${sm.groups} ${L.groups} · ${L.reclaim} ${Fmt.bytes(sm.reclaim)}", fontWeight = FontWeight.SemiBold)
            Row(Modifier.padding(vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                FilterChip(selected = kind == null, onClick = { kind = null; core.setKind(null) }, label = { Text(L.all) })
                listOf("image" to sm.images, "audio" to sm.audio, "video" to sm.video, "other" to sm.other).filter { it.second > 0u }.forEach { (k, n) ->
                    FilterChip(selected = kind == k, onClick = { kind = k; core.setKind(k) }, label = { Text("${L.kind(k)} $n") })
                }
            }
        } ?: Text(L.notScanned)
        if (summary != null && groups.isEmpty()) Text(L.noResults, Modifier.padding(top = 24.dp))
        LazyColumn(Modifier.weight(1f)) {
            items(groups, key = { it.group.id }) { gv ->
                GroupRow(gv, gv.group.id == current) { onPick(gv.group.id) }
            }
        }
        val selBytes = groups.sumOf { gv -> gv.group.members.filter { it.id in gv.selected }.sumOf { it.size } }
        val selCount = groups.sumOf { it.selected.size }
        var confirm by remember { mutableStateOf(false) }
        var result by remember { mutableStateOf<String?>(null) }
        var undoBatch by remember { mutableStateOf<Long?>(null) }
        Text("${L.toDelete}: $selCount · ${Fmt.bytes(selBytes)}", Modifier.padding(top = 8.dp), fontWeight = FontWeight.Medium)
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { core.selectSuggested(false) }) { Text(L.clearAll, maxLines = 1) }
            TextButton(onClick = { core.selectSuggested(true) }) { Text(L.selectAll, maxLines = 1) }
        }
        Button(onClick = { confirm = true }, enabled = selCount > 0, modifier = Modifier.fillMaxWidth()) { Text(L.deleteSelected, maxLines = 1) }
        result?.let {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(it, Modifier.weight(1f), fontSize = 13.sp, color = MaterialTheme.colorScheme.primary)
                undoBatch?.let { b ->
                    TextButton(onClick = {
                        val n = org.kfil.shared.Quarantine.restore(Platform.dataDir, b)
                        undoBatch = null
                        result = "${L.restored}: $n · ${L.rescanHint}"
                    }) { Text(L.undo) }
                }
            }
        }
        if (confirm) {
            AlertDialog(
                onDismissRequest = { confirm = false },
                title = { Text(L.confirmDelete) },
                text = { Text("$selCount · ${Fmt.bytes(selBytes)}") },
                confirmButton = {
                    TextButton(onClick = {
                        confirm = false
                        val paths = core.selectedPaths()
                        val batch = System.currentTimeMillis()
                        val ok = paths.filter { Platform.trash(it.second, batch) }.map { it.first }
                        core.removed(ok)
                        undoBatch = if (org.kfil.shared.Quarantine.lastBatch(Platform.dataDir) == batch) batch else null
                        result = "${L.moved}: ${ok.size}" + if (ok.size < paths.size) " · ${L.failed}: ${paths.size - ok.size}" else ""
                    }) { Text(L.yes) }
                },
                dismissButton = { TextButton(onClick = { confirm = false }) { Text(L.no) } },
            )
        }
    }
}

@Composable
fun GroupRow(gv: GroupView, active: Boolean, onClick: () -> Unit) {
    val g = gv.group
    val bg = if (active) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(bg).clickable(onClick = onClick).padding(horizontal = 10.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(Fmt.name((g.members.firstOrNull { it.keep } ?: g.members.first()).path), maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 14.sp)
            Text("${L.rel(g.top)} · ${L.kind(g.kind)} · ${g.members.size}", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        val sel = g.members.filter { it.id in gv.selected }.sumOf { it.size }
        Text(Fmt.bytes(sel), fontSize = 13.sp)
    }
}

@Composable
fun GroupDetail(core: Core, current: Long?, modifier: Modifier) {
    val groups by core.groups.collectAsState()
    val gv = groups.firstOrNull { it.group.id == current }
    Column(modifier.padding(12.dp)) {
        if (gv == null) return@Column
        val g = gv.group
        val session = remember(g.id) { org.kfil.shared.CompareSession(core.engine, g, FfmpegPlayer()) }
        DisposableEffect(session) { onDispose { session.close() } }
        Text(L.rel(g.top) + " · " + g.members.size, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
        if (session.usable) org.kfil.shared.CompareControls(session)
        Spacer(Modifier.height(8.dp))
        LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(Links.ordered(g), key = { it.id }) { m ->
                MemberCard(m, m.id in gv.selected, if (m.keep) null else Links.forMember(g, m)?.let { Links.describe(it, m, g) }, { core.toggle(g.id, m.id) }) {
                    val index = session.members.indexOfFirst { it.id == m.id }
                    if (session.usable && index >= 0) org.kfil.shared.MemberPlayback(session, m, index)
                }
            }
        }
    }
}

@Composable
fun MemberCard(m: FfiMember, selected: Boolean, relation: String?, onToggle: () -> Unit, extra: @Composable () -> Unit = {}) {
    val border = if (selected) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.outlineVariant
    Column(Modifier.fillMaxWidth().border(1.dp, border, RoundedCornerShape(10.dp)).padding(10.dp)) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        val thumb by produceState<ImageBitmap?>(null, m.path) { value = withContext(Dispatchers.IO) { Thumbs.load(m.path, m.kind, m.duration) } }
        Box(Modifier.size(120.dp, 90.dp).clip(RoundedCornerShape(6.dp)).background(MaterialTheme.colorScheme.surfaceVariant), contentAlignment = Alignment.Center) {
            val t = thumb
            if (t != null) Image(t, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            else Text(L.kind(m.kind), fontSize = 12.sp)
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(Fmt.name(m.path), fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(Fmt.dir(m.path), fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant, style = androidx.compose.ui.text.TextStyle(textDirection = androidx.compose.ui.text.style.TextDirection.Content))
            val info = listOfNotNull(Fmt.bytes(m.size), Fmt.dims(m.width, m.height), m.duration?.let { Fmt.time(it) }).joinToString(" · ")
            Text(info, fontSize = 12.sp)
            if (relation != null) Text(relation, fontSize = 12.sp, color = MaterialTheme.colorScheme.tertiary, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Row {
                TextButton(onClick = { Platform.open(m.path) }) { Text(L.open) }
                TextButton(onClick = { Platform.reveal(m.path) }) { Text(L.showFolder) }
            }
        }
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Checkbox(checked = selected, onCheckedChange = { onToggle() })
            Text(if (selected) L.toDelete else L.keep, fontSize = 12.sp, color = if (selected) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary)
        }
    }
    extra()
    }
}

@Composable
fun ModelSection(core: Core, s: Settings, locked: Boolean) {
    val entries by core.modelEntries.collectAsState()
    val prog by core.modelProgress.collectAsState()
    val err by core.modelError.collectAsState()
    Text(L.model, fontSize = 14.sp, fontWeight = FontWeight.Medium, modifier = Modifier.padding(top = 10.dp))
    entries.forEach { e ->
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            RadioButton(selected = s.model == e.id, onClick = { core.selectModel(e.id) }, enabled = !locked && e.path != null)
            Text(when (e.id) { "builtin" -> L.modelBuiltin; "dinov2" -> L.modelAdvanced; else -> e.label }, Modifier.weight(1f), fontSize = 13.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            val p = prog[e.id]
            when {
                p != null -> LinearProgressIndicator(progress = { p }, modifier = Modifier.width(70.dp))
                e.path == null -> TextButton(onClick = { core.downloadAdvanced() }, enabled = !locked) { Text(L.download + " · " + e.sizeMb + "MB") }
                e.id != "builtin" -> TextButton(onClick = { core.removeModel(e.id) }, enabled = !locked) { Text(L.remove) }
            }
        }
    }
    var url by remember { mutableStateOf("") }
    Row(verticalAlignment = Alignment.CenterVertically) {
        TextButton(onClick = {
            val ch = JFileChooser()
            ch.fileFilter = javax.swing.filechooser.FileNameExtensionFilter("ONNX", "onnx")
            if (ch.showOpenDialog(null) == JFileChooser.APPROVE_OPTION) ch.selectedFile?.let { f -> core.importModel(f.name, f.inputStream()) }
        }, enabled = !locked) { Text(L.importFile) }
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        androidx.compose.material3.OutlinedTextField(value = url, onValueChange = { url = it }, singleLine = true, modifier = Modifier.weight(1f), textStyle = androidx.compose.ui.text.TextStyle(fontSize = 12.sp, textDirection = androidx.compose.ui.text.style.TextDirection.Ltr), placeholder = { Text("https://…/model.onnx", fontSize = 12.sp) })
        TextButton(onClick = { core.importModelUrl(url.trim()); url = "" }, enabled = !locked && url.startsWith("http")) { Text(L.importUrl) }
    }
    prog["url"]?.let { LinearProgressIndicator(progress = { it }, modifier = Modifier.fillMaxWidth()) }
    err?.let { Text(L.modelFailed + ": " + it, color = MaterialTheme.colorScheme.error, fontSize = 12.sp, maxLines = 3, overflow = TextOverflow.Ellipsis) }
    val auto = s.similarThreshold <= 0f
    val shown = if (auto) core.models.defaultThreshold(s.model) else s.similarThreshold
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(L.similarity + ": " + String.format(java.util.Locale.US, "%.2f", shown) + if (auto) " (" + L.auto + ")" else "", Modifier.weight(1f), fontSize = 13.sp)
        if (!auto) TextButton(onClick = { core.updateSettings { it.copy(similarThreshold = 0f) } }) { Text(L.auto) }
    }
    Slider(value = shown, onValueChange = { v -> core.updateSettings { it.copy(similarThreshold = Math.round(v * 100) / 100f) } }, valueRange = 0.6f..0.98f, enabled = !locked)
}
