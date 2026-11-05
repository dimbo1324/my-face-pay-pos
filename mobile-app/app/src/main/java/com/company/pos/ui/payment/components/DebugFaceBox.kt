package com.company.pos.ui.payment.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import com.company.pos.ui.payment.FaceTracking
import com.company.pos.ui.payment.toView
import com.company.pos.ui.theme.PosTheme

/** Служебная отладочная рамка. На экране покупателя по умолчанию выключена. */
@Composable
fun DebugFaceBox(
    face: FaceTracking,
    modifier: Modifier = Modifier,
) {
    val color = PosTheme.colors.caution
    Canvas(modifier.fillMaxSize()) {
        val r = face.box.toView(face.frame, size)
        drawRect(color, r.topLeft, r.size, style = Stroke(width = 2.dp.toPx()))
    }
}
