package org.kfil.android

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.media.MediaPlayer
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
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
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.kfil.shared.Core
import org.kfil.shared.Fmt
import org.kfil.shared.GroupView
import org.kfil.shared.L
import org.kfil.shared.Links
import uniffi.kfil_ffi.FfiMember

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val core = App.core(this)
        core.estimate()
        core.refresh()
        if (core.running()) core.watch()
        setContent { Root(core) }
    }
}

@Composable
fun Root(core: Core) {
    val ctx = LocalContext.current
    val settings by core.settings.collectAsState()
    val dark = isSystemInDarkTheme()
    val scheme = when {
        Build.VERSION.SDK_INT >= 31 && dark -> dynamicDarkColorScheme(ctx)
        Build.VERSION.SDK_INT >= 31 -> dynamicLightColorScheme(ctx)
        dark -> darkColorScheme()
        else -> lightColorScheme()
    }
    settings.language
    MaterialTheme(colorScheme = scheme) {
        CompositionLocalProvider(LocalLayoutDirection provides if (L.he) LayoutDirection.Rtl else LayoutDirection.Ltr) {
            Main(core)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Main(core: Core) {
    var tab by remember { mutableStateOf(0) }
    var group by remember { mutableStateOf<Long?>(null) }
    BackHandler(enabled = group != null || tab != 0) { if (group != null) group = null else tab = 0 }
    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(L.appName, fontWeight = FontWeight.Bold) },
                navigationIcon = { if (group != null) TextButton(onClick = { group = null }) { Text(if (L.he) "→" else "←", fontSize = 20.sp) } },
                actions = { TextButton(onClick = { core.updateSettings { it.copy(language = if (L.he) "en" else "he") } }) { Text(L.language) } },
            )
        },
        bottomBar = {
            if (group == null) NavigationBar {
                NavigationBarItem(selected = tab == 0, onClick = { tab = 0 }, icon = { Text("◎") }, label = { Text(if (L.he) "סריקה" else "Scan") })
                NavigationBarItem(selected = tab == 1, onClick = { tab = 1 }, icon = { Text("▤") }, label = { Text(L.results) })
                NavigationBarItem(selected = tab == 2, onClick = { tab = 2 }, icon = { Text("⚙") }, label = { Text(L.settings) })
            }
        },
    ) { pad ->
        Box(Modifier.padding(pad).fillMaxSize()) {
            when {
                group != null -> GroupScreen(core, group!!)
                tab == 0 -> ScanScreen(core) { tab = 1 }
                tab == 1 -> ResultsScreen(core) { group = it }
                else -> SettingsScreen(core)
            }
        }
    }
}

@Composable
fun Section(title: String, content: @Composable () -> Unit) {
    Card(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
        Column(Modifier.padding(14.dp)) {
            Text(title, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(bottom = 6.dp))
            content()
        }
    }
}

@Composable
fun ScanScreen(core: Core, openResults: () -> Unit) {
    val ctx = LocalContext.current
    val s by core.status.collectAsState()
    val settings by core.settings.collectAsState()
    val est by core.estimates.collectAsState()
    val rec by core.recommended.collectAsState()
    var access by remember { mutableStateOf(Files.hasAccess(ctx)) }
    val lifecycle = LocalLifecycleOwner.current
    DisposableEffect(lifecycle) {
        val obs = LifecycleEventObserver { _, e -> if (e == Lifecycle.Event.ON_RESUME) access = Files.hasAccess(ctx) }
        lifecycle.lifecycle.addObserver(obs)
        onDispose { lifecycle.lifecycle.removeObserver(obs) }
    }
    val legacyPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { access = Files.hasAccess(ctx) }
    val notifPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
    val tree = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        uri?.let { Files.treeToPath(it) }?.let { p -> core.updateSettings { st -> st.copy(roots = (st.roots + p).distinct()) } }
    }
    val locked = s.state == "running" || s.state == "paused"
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(12.dp)) {
        if (!access) {
            Section(L.permission) {
                Button(onClick = {
                    val i = Files.accessIntent(ctx)
                    if (i != null) ctx.startActivity(i) else legacyPerm.launch(arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE))
                }) { Text(L.grant) }
            }
        }
        Section(L.state(s.state)) {
            if (locked) {
                Text(L.phase(s.phase) + " " + Fmt.iso("(${s.phaseIndex + 1u}/${s.phases})"), fontSize = 14.sp)
                val frac = if (s.total > 0u) s.done.toFloat() / s.total.toFloat() else 0f
                LinearProgressIndicator(progress = { (s.phaseIndex.toFloat() + frac) / s.phases.toFloat() }, modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp))
                Text(listOfNotNull(
                    if (s.total > 0u) Fmt.iso("${s.done}/${s.total}") else null,
                    s.etaS?.let { "${L.eta} ${Fmt.span(it)}" },
                    "${L.elapsed} ${Fmt.span(s.elapsedS)}",
                ).joinToString(" · "), fontSize = 13.sp)
                if (s.current.isNotEmpty()) Text(Fmt.name(s.current), fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (s.state == "running") OutlinedButton(onClick = { ScanService.start(ctx, ScanService.ACTION_PAUSE) }) { Text(L.pause) }
                    else Button(onClick = { ScanService.start(ctx, ScanService.ACTION_RESUME) }) { Text(L.resume) }
                    OutlinedButton(onClick = { ScanService.start(ctx, ScanService.ACTION_STOP) }) { Text(L.stop) }
                }
            } else {
                if (s.state == "done") {
                    Text("${s.files} ${L.files} · ${s.groups} ${L.groups} · ${L.reclaim} ${Fmt.bytes(s.reclaim)}", fontSize = 14.sp)
                    TextButton(onClick = openResults) { Text(L.results) }
                }
                s.error?.let { Text(it, color = MaterialTheme.colorScheme.error, fontSize = 13.sp) }
                Button(
                    onClick = {
                        if (Build.VERSION.SDK_INT >= 33) notifPerm.launch(Manifest.permission.POST_NOTIFICATIONS)
                        ScanService.start(ctx)
                    },
                    enabled = access && settings.roots.isNotEmpty(),
                    modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
                ) { Text(if (s.state == "done") L.rescan else L.start) }
            }
        }
        Section(L.folders) {
            settings.roots.forEach { r ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(r, Modifier.weight(1f), fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, style = androidx.compose.ui.text.TextStyle(textDirection = androidx.compose.ui.text.style.TextDirection.Content))
                    TextButton(onClick = { core.updateSettings { it.copy(roots = it.roots - r) } }, enabled = !locked) { Text(L.remove) }
                }
            }
            OutlinedButton(onClick = { tree.launch(null) }, enabled = !locked) { Text(L.addFolder) }
        }
        Section(L.kinds) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                FilterChip(selected = settings.images, onClick = { core.updateSettings { it.copy(images = !it.images) } }, label = { Text(L.kind("image")) }, enabled = !locked)
                FilterChip(selected = settings.audio, onClick = { core.updateSettings { it.copy(audio = !it.audio) } }, label = { Text(L.kind("audio")) }, enabled = !locked)
                FilterChip(selected = settings.video, onClick = { core.updateSettings { it.copy(video = !it.video) } }, label = { Text(L.kind("video")) }, enabled = !locked)
                FilterChip(selected = settings.other, onClick = { core.updateSettings { it.copy(other = !it.other) } }, label = { Text(L.kind("other")) }, enabled = !locked)
            }
        }
        Section(L.level) {
            val chosen = settings.level.ifBlank { rec ?: "Normal" }
            listOf("Basic", "Normal", "Full").forEach { l ->
                val e = est.firstOrNull { it.level.name.equals(l, true) }
                Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable(enabled = !locked) { core.updateSettings { it.copy(level = l) } }.padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                    RadioButton(selected = chosen == l, onClick = { core.updateSettings { it.copy(level = l) } }, enabled = !locked)
                    Column(Modifier.weight(1f)) {
                        Text(L.levelName(l) + if (rec == l) " · ${L.recommended}" else "", fontSize = 15.sp)
                        Text(L.levelInfo(l) + (e?.takeIf { it.seconds >= 1.0 }?.let { " · ${L.estimate} ${Fmt.span(it.seconds)}" } ?: ""), fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
            if (chosen == "Full") ModelSection(core, settings, locked)
        }
    }
}

@Composable
fun ResultsScreen(core: Core, openGroup: (Long) -> Unit) {
    val ctx = LocalContext.current
    val groups by core.groups.collectAsState()
    val summary by core.summary.collectAsState()
    var kind by remember { mutableStateOf(core.kindFilter) }
    var confirm by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<String?>(null) }
    var pending by remember { mutableStateOf<List<Long>>(emptyList()) }
    var undoBatch by remember { mutableStateOf<Long?>(null) }
    val trash = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { r ->
        if (r.resultCode == Activity.RESULT_OK) {
            core.removed(pending)
            result = "${L.moved}: ${pending.size}"
        }
        pending = emptyList()
    }
    Column(Modifier.fillMaxSize().padding(horizontal = 12.dp)) {
        val sm = summary
        if (sm == null) {
            Text(L.notScanned, Modifier.padding(16.dp))
            return@Column
        }
        Text("${sm.groups} ${L.groups} · ${L.reclaim} ${Fmt.bytes(sm.reclaim)}", fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(top = 8.dp))
        LazyRow(Modifier.padding(vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            item { FilterChip(selected = kind == null, onClick = { kind = null; core.setKind(null) }, label = { Text(L.all) }) }
            items(listOf("image" to sm.images, "audio" to sm.audio, "video" to sm.video, "other" to sm.other).filter { it.second > 0u }) { (k, n) ->
                FilterChip(selected = kind == k, onClick = { kind = k; core.setKind(k) }, label = { Text("${L.kind(k)} $n") })
            }
        }
        if (groups.isEmpty()) Text(L.noResults, Modifier.padding(16.dp))
        LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            items(groups, key = { it.group.id }) { gv -> GroupCard(gv) { openGroup(gv.group.id) } }
        }
        val selCount = groups.sumOf { it.selected.size }
        val selBytes = groups.sumOf { gv -> gv.group.members.filter { it.id in gv.selected }.sumOf { it.size } }
        result?.let {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(it, Modifier.weight(1f), fontSize = 13.sp, color = MaterialTheme.colorScheme.primary)
                undoBatch?.let { b ->
                    TextButton(onClick = {
                        val n = org.kfil.shared.Quarantine.restore(ctx.filesDir, b)
                        undoBatch = null
                        result = "${L.restored}: $n · ${L.rescanHint}"
                    }) { Text(L.undo) }
                }
            }
        }
        Text("${L.toDelete}: $selCount · ${Fmt.bytes(selBytes)}", fontSize = 13.sp, fontWeight = FontWeight.Medium, modifier = Modifier.padding(top = 6.dp))
        Row(Modifier.fillMaxWidth().padding(bottom = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.End) {
            TextButton(onClick = { core.selectSuggested(selCount == 0) }) { Text(if (selCount == 0) L.selectAll else L.clearAll) }
            Button(onClick = { confirm = true }, enabled = selCount > 0) { Text(L.deleteSelected) }
        }
    }
    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text(L.confirmDelete) },
            confirmButton = {
                TextButton(onClick = {
                    confirm = false
                    val sel = core.selectedPaths()
                    val media = sel.mapNotNull { (id, p) -> Files.mediaUri(ctx, p)?.let { Triple(id, p, it) } }
                    val rest = sel.filter { s -> media.none { it.first == s.first } }
                    val batch = System.currentTimeMillis()
                    val moved = rest.filter { Files.quarantine(ctx, batch, it.second) }.map { it.first }
                    core.removed(moved)
                    val req = if (media.isNotEmpty()) Files.trashRequest(ctx, media.map { it.third }) else null
                    if (req != null) {
                        pending = media.map { it.first }
                        trash.launch(IntentSenderRequest.Builder(req.intentSender).build())
                    } else {
                        val ok = media.filter { Files.quarantine(ctx, batch, it.second) }.map { it.first }
                        core.removed(ok)
                        result = "${L.moved}: ${moved.size + ok.size}"
                    }
                    if (moved.isNotEmpty()) undoBatch = batch
                }) { Text(L.yes) }
            },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text(L.no) } },
        )
    }
}

@Composable
fun Thumb(m: FfiMember, modifier: Modifier) {
    val bmp by produceState<android.graphics.Bitmap?>(null, m.path) { value = withContext(Dispatchers.IO) { Files.thumb(m.path, m.kind) } }
    Box(modifier.clip(RoundedCornerShape(8.dp)).background(MaterialTheme.colorScheme.surfaceVariant), contentAlignment = Alignment.Center) {
        val b = bmp
        if (b != null) Image(b.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else Text(L.kind(m.kind), fontSize = 11.sp)
    }
}

@Composable
fun GroupCard(gv: GroupView, onClick: () -> Unit) {
    val g = gv.group
    Card(Modifier.fillMaxWidth().clickable(onClick = onClick)) {
        Column(Modifier.padding(10.dp)) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                g.members.take(3).forEach { m -> Thumb(m, Modifier.size(84.dp, 64.dp)) }
            }
            Spacer(Modifier.height(6.dp))
            Text(Fmt.name((g.members.firstOrNull { it.keep } ?: g.members.first()).path), maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 14.sp)
            val sel = g.members.filter { it.id in gv.selected }.sumOf { it.size }
            Text("${L.rel(g.top)} · ${g.members.size} · ${Fmt.bytes(sel)}", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
fun GroupScreen(core: Core, id: Long) {
    val ctx = LocalContext.current
    val groups by core.groups.collectAsState()
    val gv = groups.firstOrNull { it.group.id == id } ?: return
    val g = gv.group
    var player by remember { mutableStateOf<MediaPlayer?>(null) }
    var playing by remember { mutableStateOf<Long?>(null) }
    DisposableEffect(Unit) { onDispose { player?.release() } }
    fun play(m: FfiMember, at: Double) {
        player?.release()
        player = null
        if (playing == m.id) { playing = null; return }
        runCatching {
            MediaPlayer().apply {
                setDataSource(m.path)
                prepare()
                seekTo((at * 1000).toInt())
                start()
                setOnCompletionListener { playing = null }
            }
        }.onSuccess { player = it; playing = m.id }
    }
    LazyColumn(Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        item { Text(L.rel(g.top) + " · " + g.members.size, fontWeight = FontWeight.SemiBold, fontSize = 17.sp) }
        items(Links.ordered(g), key = { it.id }) { m ->
            val selected = m.id in gv.selected
            val link = Links.forMember(g, m)
            val start = Links.startOf(link, m)
            Column(Modifier.fillMaxWidth().border(1.dp, if (selected) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(12.dp)).padding(10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Thumb(m, Modifier.size(110.dp, 82.dp))
                    Spacer(Modifier.width(10.dp))
                    Column(Modifier.weight(1f)) {
                        Text(Fmt.name(m.path), fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis, fontSize = 14.sp, style = androidx.compose.ui.text.TextStyle(textDirection = androidx.compose.ui.text.style.TextDirection.Content))
                        Text(Fmt.dir(m.path), fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant, style = androidx.compose.ui.text.TextStyle(textDirection = androidx.compose.ui.text.style.TextDirection.Content))
                        Text(listOfNotNull(Fmt.bytes(m.size), Fmt.dims(m.width, m.height), m.duration?.let { Fmt.time(it) }).joinToString(" · "), fontSize = 12.sp)
                        if (!m.keep && link != null) Text(Links.describe(link, m, g), fontSize = 12.sp, color = MaterialTheme.colorScheme.tertiary, maxLines = 4, overflow = TextOverflow.Ellipsis)
                    }
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Checkbox(checked = selected, onCheckedChange = { core.toggle(g.id, m.id) })
                        Text(if (selected) L.toDelete else L.keep, fontSize = 11.sp, color = if (selected) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary)
                    }
                }
                Row {
                    TextButton(onClick = { Files.open(ctx, m.path) }) { Text(L.open) }
                    if (m.kind == "audio" || m.kind == "video") TextButton(onClick = { play(m, start) }) { Text(if (playing == m.id) L.stopPlay else L.play) }
                }
            }
        }
    }
}

@Composable
fun SettingsScreen(core: Core) {
    val s by core.settings.collectAsState()
    val tree = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        uri?.let { Files.treeToPath(it) }?.let { p -> core.updateSettings { st -> st.copy(preferred = p) }; core.refresh() }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(12.dp)) {
        Section(L.settings) {
            Row(verticalAlignment = Alignment.CenterVertically) { Text(L.onlyCharging, Modifier.weight(1f)); Switch(s.onlyCharging, { v -> core.updateSettings { it.copy(onlyCharging = v) } }) }
            Row(verticalAlignment = Alignment.CenterVertically) { Text(L.hidden, Modifier.weight(1f)); Switch(s.hidden, { v -> core.updateSettings { it.copy(hidden = v) } }) }
            Row(verticalAlignment = Alignment.CenterVertically) { Text(L.partial, Modifier.weight(1f)); Switch(s.partial, { v -> core.updateSettings { it.copy(partial = v) }; core.refresh() }) }
            Row(verticalAlignment = Alignment.CenterVertically) { Text(L.similar, Modifier.weight(1f)); Switch(s.similar, { v -> core.updateSettings { it.copy(similar = v) }; core.refresh() }) }
            val cores = Runtime.getRuntime().availableProcessors()
            val th = if (s.threads <= 0) cores else s.threads
            Text("${L.threads}: $th / $cores", modifier = Modifier.padding(top = 8.dp))
            Slider(value = th.toFloat(), onValueChange = { v ->
                val n = v.toInt().coerceIn(1, cores)
                core.updateSettings { it.copy(threads = n) }
                core.setThreads(n)
            }, valueRange = 1f..cores.toFloat(), steps = (cores - 2).coerceAtLeast(0))
        }
        val ctx = LocalContext.current
        var q by remember { mutableStateOf(org.kfil.shared.Quarantine.stats(ctx.filesDir)) }
        if (q.first > 0) Section(L.quarantine) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("${q.first} ${L.files} · ${Fmt.bytes(q.second)}", Modifier.weight(1f))
                TextButton(onClick = { org.kfil.shared.Quarantine.empty(ctx.filesDir); q = org.kfil.shared.Quarantine.stats(ctx.filesDir) }) { Text(L.emptyIt) }
            }
        }
        Section(L.preferred) {
            Text(s.preferred.ifBlank { L.none }, fontSize = 13.sp, style = androidx.compose.ui.text.TextStyle(textDirection = androidx.compose.ui.text.style.TextDirection.Content))
            Row {
                TextButton(onClick = { tree.launch(null) }) { Text(L.addFolder) }
                if (s.preferred.isNotBlank()) TextButton(onClick = { core.updateSettings { it.copy(preferred = "") }; core.refresh() }) { Text(L.remove) }
            }
        }
    }
}

@Composable
fun ModelSection(core: Core, s: org.kfil.shared.Settings, locked: Boolean) {
    val ctx = LocalContext.current
    val entries by core.modelEntries.collectAsState()
    val prog by core.modelProgress.collectAsState()
    val err by core.modelError.collectAsState()
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            val name = ctx.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null } ?: "model.onnx"
            ctx.contentResolver.openInputStream(uri)?.let { core.importModel(name, it) }
        }
    }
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
    TextButton(onClick = { pick.launch(arrayOf("*/*")) }, enabled = !locked) { Text(L.importFile) }
    var url by remember { mutableStateOf("") }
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
