package com.company.pos.ui.payment.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.company.pos.ui.payment.FaceTracking
import com.company.pos.ui.payment.toView
import com.company.pos.ui.theme.PosTheme

/** Diagnostic rectangle around the detected face; off by default, enabled in settings. */
@Composable
fun DebugFaceBox(
    face: FaceTracking,
    modifier: Modifier = Modifier,
) {
    val color = PosTheme.colors.caution

    Canvas(modifier.fillMaxSize().testTag("debug-face-box")) {
        val rect = face.box.toView(face.frame, size)

        drawRoundRect(color, rect.topLeft, rect.size, CornerRadius(12.dp.toPx()), style = Stroke(width = 2.dp.toPx()))
    }
}
