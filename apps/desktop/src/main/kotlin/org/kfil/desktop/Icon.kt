package org.kfil.desktop

import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.painter.Painter

object AppIcon : Painter() {
    override val intrinsicSize = Size(256f, 256f)

    override fun DrawScope.onDraw() {
        val w = size.width
        val r = CornerRadius(w * 0.12f, w * 0.12f)
        drawRoundRect(Color(0xFF1E5EFF), Offset(w * 0.06f, w * 0.06f), Size(w * 0.58f, w * 0.58f), r)
        drawRoundRect(Color(0xFF00B894), Offset(w * 0.36f, w * 0.36f), Size(w * 0.58f, w * 0.58f), r)
        drawRoundRect(Color.White, Offset(w * 0.36f, w * 0.36f), Size(w * 0.28f, w * 0.28f), CornerRadius(w * 0.05f, w * 0.05f), style = Stroke(w * 0.05f))
    }
}
