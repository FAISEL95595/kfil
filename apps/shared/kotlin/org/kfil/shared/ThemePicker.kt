package org.kfil.shared

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable

@Composable
fun ThemePicker(core: Core, current: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(androidx.compose.ui.unit.Dp(6f))) {
        listOf("" to L.themeSystem, "light" to L.themeLight, "dark" to L.themeDark).forEach { (v, label) ->
            FilterChip(selected = current == v, onClick = { core.updateSettings { it.copy(theme = v) } }, label = { Text(label) })
        }
    }
}

