package com.company.pos.ui.designsystem

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.company.pos.domain.Money
import com.company.pos.ui.theme.PosTheme

private const val MIN_AMOUNT_SP = 28f

@Composable
fun AmountText(money: Money, modifier: Modifier = Modifier) {
    val colors = PosTheme.colors
    val baseStyle = PosTheme.type.amount

    var fontSize by remember(money) { mutableStateOf(baseStyle.fontSize) }
    var readyToDraw by remember(money) { mutableStateOf(false) }

    val text = remember(money, colors) {
        buildAnnotatedString {
            if (money.symbol == "$" || money.symbol == "\$U") {
                withStyle(SpanStyle(fontSize = 0.55.em, color = colors.textSecondary)) {
                    append(money.symbol)
                    if (money.symbol == "\$U") append(" ")
                }
            }
            append(money.wholeText)
            withStyle(SpanStyle(fontSize = 0.55.em, color = colors.textSecondary)) {
                append(money.tailText)
                if (money.symbol == "₽") {
                    append("\u00A0")
                    append(money.symbol)
                }
            }
        }
    }

    Text(
        text = text,
        modifier = modifier
            .fillMaxWidth()
            .drawWithContent { if (readyToDraw) drawContent() },
        style = baseStyle.copy(
            color = colors.textPrimary,
            fontSize = fontSize,
            textAlign = TextAlign.Center,
        ),
        maxLines = 1,
        softWrap = false,
        overflow = TextOverflow.Clip,
        onTextLayout = { result ->
            if (result.didOverflowWidth && fontSize.value > MIN_AMOUNT_SP) {
                fontSize = (fontSize.value * 0.92f).sp
            } else {
                readyToDraw = true
            }
        },
    )
}