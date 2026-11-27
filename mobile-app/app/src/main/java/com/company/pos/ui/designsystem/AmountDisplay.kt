package com.company.pos.ui.designsystem

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.FormattedMoney
import com.company.pos.domain.Money
import com.company.pos.domain.MoneyFormatter
import com.company.pos.ui.theme.PosMotion
import com.company.pos.ui.theme.PosTheme

/**
 * The amount in display type: a small leading symbol, large whole part and a muted
 * fraction. Every character rolls vertically when it changes, like a mechanical counter.
 * [shadow] lifts the digits off a picture behind them (the flag field).
 */
@Composable
fun AmountDisplay(
    money: Money,
    language: AppLanguage,
    modifier: Modifier = Modifier,
    size: TextUnit = 64.sp,
    contentAlignment: Alignment = Alignment.Center,
    shadow: Shadow? = null,
) {
    val colors = PosTheme.colors
    val formatted = remember(money, language) { MoneyFormatter(language).format(money) }

    BoxWithConstraints(modifier.fillMaxWidth(), contentAlignment = contentAlignment) {
        val fitted = AmountSizing.fit(formatted, size.value, maxWidth.value / LocalDensity.current.fontScale).sp
        val digitStyle =
            PosTheme.type.display.copy(
                fontSize = fitted,
                lineHeight = fitted * 1.06f,
                color = colors.textPrimary,
                shadow = shadow,
            )
        val minorStyle = digitStyle.copy(fontSize = fitted * AmountSizing.MINOR_SCALE, color = colors.textSecondary)

        Row(
            modifier = Modifier.semantics(mergeDescendants = true) { contentDescription = formatted.full },
            verticalAlignment = Alignment.Bottom,
            horizontalArrangement = Arrangement.Center,
        ) {
            Text(
                text = formatted.symbol,
                style = minorStyle.copy(color = colors.accentInk),
                modifier = Modifier.padding(end = 8.dp, bottom = (fitted.value * 0.16f).dp),
            )
            RollingText(formatted.whole, digitStyle)
            RollingText(formatted.fraction, minorStyle, Modifier.padding(bottom = (fitted.value * 0.16f).dp))
        }
    }
}

/** Shrinks the amount so that even 9 digits fit one line on a 360 dp terminal. */
object AmountSizing {
    const val MINOR_SCALE = 0.46f
    private const val DIGIT_EM = 0.64f
    private const val SYMBOL_GAP_EM = 0.2f

    /** Largest font size, at most [preferredSp], at which [amount] fits [availableSp] wide. */
    fun fit(
        amount: FormattedMoney,
        preferredSp: Float,
        availableSp: Float,
    ): Float {
        val ems =
            amount.whole.length * DIGIT_EM + (amount.symbol.length + amount.fraction.length) * DIGIT_EM * MINOR_SCALE +
                SYMBOL_GAP_EM

        return minOf(preferredSp, availableSp / ems)
    }
}

@Composable
private fun RollingText(
    text: String,
    style: TextStyle,
    modifier: Modifier = Modifier,
) {
    Row(modifier) {
        text.forEachIndexed { index, char ->
            val key = text.length - index

            AnimatedContent(
                targetState = char,
                transitionSpec = {
                    val up = targetState > initialState

                    (
                        slideInVertically(tween(PosMotion.MEDIUM, easing = PosMotion.EmphasizedDecelerate)) {
                            if (up) it else -it
                        } +
                            fadeIn(tween(PosMotion.SHORT))
                    ).togetherWith(
                        slideOutVertically(tween(PosMotion.MEDIUM)) { if (up) -it else it } +
                            fadeOut(tween(PosMotion.SHORT)),
                    ).using(SizeTransform(clip = true))
                },
                label = "digit-$key",
            ) { value ->
                Text(text = value.toString(), style = style, maxLines = 1, softWrap = false)
            }
        }
    }
}
