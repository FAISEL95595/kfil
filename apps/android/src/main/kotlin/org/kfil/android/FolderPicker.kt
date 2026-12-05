package org.kfil.android

import android.os.Environment
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.kfil.shared.L
import java.io.File

private fun shortcuts(): List<Pair<String, File>> {
    val main = Environment.getExternalStorageDirectory()
    val out = mutableListOf(
        L.mainStorage to main,
        L.downloads to File(main, Environment.DIRECTORY_DOWNLOADS),
        L.camera to File(main, Environment.DIRECTORY_DCIM),
        L.musicDir to File(main, Environment.DIRECTORY_MUSIC),
        L.whatsapp to File(main, "Android/media/com.whatsapp/WhatsApp/Media"),
        L.whatsapp to File(main, "WhatsApp/Media"),
    )
    File("/storage").listFiles()?.filter { it.isDirectory && it.name != "emulated" && it.name != "self" && it.canRead() }?.forEach { out.add(L.sdCard + " " + it.name to it) }
    return out.filter { it.second.isDirectory }.distinctBy { it.first }
}

@Composable
fun FolderPicker(onPick: (String) -> Unit, onDismiss: () -> Unit) {
    var dir by remember { mutableStateOf(Environment.getExternalStorageDirectory()) }
    val subs = remember(dir) {
        dir.listFiles()?.filter { it.isDirectory && !it.name.startsWith(".") }?.sortedBy { it.name.lowercase() } ?: emptyList()
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(dir.path, fontSize = 15.sp, maxLines = 2, overflow = TextOverflow.Ellipsis, style = TextStyle(textDirection = TextDirection.Content)) },
        text = {
            Column {
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    shortcuts().forEach { (label, f) -> AssistChip(onClick = { dir = f }, label = { Text(label) }) }
                }
                val parent = dir.parentFile
                if (parent != null && dir.path != "/storage" && parent.canRead()) {
                    TextButton(onClick = { dir = parent }) { Text("↑ " + L.up) }
                }
                HorizontalDivider()
                LazyColumn(Modifier.heightIn(max = 360.dp)) {
                    items(subs, key = { it.path }) { f ->
                        Text(
                            "📁 " + f.name,
                            Modifier.fillMaxWidth().clickable { dir = f }.padding(vertical = 10.dp, horizontal = 4.dp),
                            fontSize = 15.sp,
                            style = TextStyle(textDirection = TextDirection.Content),
                        )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = { onPick(dir.path) }) { Text(L.chooseThis) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(L.cancel) } },
    )
}
