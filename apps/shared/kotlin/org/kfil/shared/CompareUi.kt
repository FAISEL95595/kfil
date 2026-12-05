package org.kfil.shared

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun RegionBar(regions: List<Region>, duration: Double, position: Double?, modifier: Modifier = Modifier, onSeek: (Double) -> Unit) {
    val same = MaterialTheme.colorScheme.outlineVariant
    val diff = MaterialTheme.colorScheme.tertiary
    val marker = MaterialTheme.colorScheme.primary
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    Canvas(
        modifier.fillMaxWidth().height(22.dp).clip(RoundedCornerShape(6.dp)).pointerInput(regions, duration, rtl) {
            detectTapGestures { o ->
                if (duration <= 0) return@detectTapGestures
                val frac = (o.x / size.width).coerceIn(0f, 1f).let { if (rtl) 1f - it else it }
                val t = frac * duration
                val r = regions.firstOrNull { t >= it.start && t < it.end }
                onSeek(if (r != null && r.level > 0f && t - r.start < 3.0) r.start else t)
            }
        },
    ) {
        if (duration <= 0) return@Canvas
        drawRect(same)
        val w = size.width
        fun x(t: Double): Float = ((t / duration).toFloat() * w).let { if (rtl) w - it else it }
        for (r in regions) {
            if (r.level <= 0f) continue
            val x0 = x(r.start)
            val x1 = x(r.end)
            val left = minOf(x0, x1)
            drawRect(diff.copy(alpha = 0.35f + 0.65f * r.level), Offset(left, 0f), Size(kotlin.math.abs(x1 - x0).coerceAtLeast(2f), size.height))
        }
        if (position != null) {
            val px = x(position.coerceIn(0.0, duration))
            drawRect(marker, Offset(px - 1.5f, 0f), Size(3f, size.height))
        }
    }
}

@Composable
fun CompareControls(s: CompareSession) {
    s.version.collectAsState().value
    val busy by s.busy.collectAsState()
    val st by s.state.collectAsState()
    var skip by remember { mutableStateOf(s.skipSame) }
    var sync by remember { mutableStateOf(s.sync) }
    var matrix by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            FilterChip(selected = !s.allMode, onClick = { s.setAll(false) }, label = { Text(L.vsKept) })
            FilterChip(selected = s.allMode, onClick = { s.setAll(true) }, label = { Text(L.allVsAll) })
            if (s.allMode) FilterChip(selected = matrix, onClick = { matrix = !matrix }, label = { Text(L.table) })
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = skip, onCheckedChange = { skip = it; s.skipSame = it })
            Text(L.skipSame, Modifier.padding(horizontal = 6.dp), fontSize = 13.sp)
            Switch(checked = sync, onCheckedChange = { sync = it; s.sync = it })
            Text(L.syncMoment, Modifier.padding(horizontal = 6.dp), fontSize = 13.sp)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Legend(MaterialTheme.colorScheme.outlineVariant, if (s.allMode) L.sharedAll else L.legendSame)
            Legend(MaterialTheme.colorScheme.tertiary, if (s.allMode) L.legendUnique else L.legendDiff)
            if (st.file != null) TextButton(onClick = { s.jumpToNextDifference() }) { Text(L.nextDifference) }
            if (st.file != null) TextButton(onClick = { s.stop() }) { Text(L.stopPlay) }
        }
        st.message?.let { Text(it, fontSize = 12.sp, color = MaterialTheme.colorScheme.primary) }
        if (busy) LinearProgressIndicator(Modifier.fillMaxWidth().padding(vertical = 4.dp))
        if (s.allMode && matrix && s.ready()) Matrix(s)
    }
}

@Composable
private fun Legend(c: Color, text: String) {
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(end = 10.dp)) {
        Box(Modifier.size(12.dp).clip(RoundedCornerShape(3.dp)).background(c))
        Text(text, Modifier.padding(start = 4.dp), fontSize = 12.sp)
    }
}

@Composable
private fun Matrix(s: CompareSession) {
    val m = s.members
    Column(Modifier.horizontalScroll(rememberScrollState()).padding(top = 6.dp)) {
        Row {
            Text("", Modifier.width(36.dp))
            m.forEachIndexed { j, _ -> Text("#${j + 1}", Modifier.width(52.dp), fontSize = 12.sp, fontWeight = FontWeight.Medium) }
        }
        m.forEachIndexed { i, a ->
            Row {
                Text("#${i + 1}", Modifier.width(36.dp), fontSize = 12.sp, fontWeight = FontWeight.Medium)
                m.forEachIndexed { j, b ->
                    val v = if (i == j) "—" else Fmt.iso("${Math.round(s.shared(a.id, b.id) * 100)}%")
                    Text(v, Modifier.width(52.dp), fontSize = 12.sp)
                }
            }
        }
        Text(L.tableHint, fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
fun MemberPlayback(s: CompareSession, m: uniffi.kfil_ffi.FfiMember, index: Int) {
    s.version.collectAsState().value
    val st by s.state.collectAsState()
    if (s.members.none { it.id == m.id }) return
    val dur = s.duration(m.id)
    val playingThis = st.file == m.id
    Column(Modifier.fillMaxWidth().padding(top = 4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { s.toggle(m.id) }) { Text(if (playingThis && st.playing) "⏸ ${L.pause}" else "▶ ${L.play}") }
            Text("#${index + 1}", fontSize = 12.sp, fontWeight = FontWeight.Medium)
            if (!s.allMode && m.id != s.ref) TextButton(onClick = { s.setRef(m.id) }) { Text(L.compareToThis, fontSize = 12.sp) }
            if (!s.allMode && m.id == s.ref) Text(" · " + L.reference, fontSize = 12.sp, color = MaterialTheme.colorScheme.primary)
            if (playingThis) Text(" · " + Fmt.time(st.position) + " / " + Fmt.time(dur), fontSize = 12.sp)
        }
        RegionBar(s.regions(m.id), dur, if (playingThis) st.position else null) { t -> s.seek(m.id, t) }
    }
}
