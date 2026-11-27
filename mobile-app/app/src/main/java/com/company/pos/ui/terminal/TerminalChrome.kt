package com.company.pos.ui.terminal

import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.company.pos.R
import com.company.pos.domain.AppLanguage
import com.company.pos.ui.designsystem.SegmentedControl
import com.company.pos.ui.designsystem.popIn
import com.company.pos.ui.theme.PosShapes
import com.company.pos.ui.theme.PosTheme

/**
 * The StreamPay wordmark: the white logo on a dark theme, the colour logo on a light one. With
 * Uruguayan Spanish and the peso the Sun of May stands before it.
 */
@Composable
fun BrandMark(
    modifier: Modifier = Modifier,
    uruguayanSun: Boolean = false,
) {
    val logo = if (PosTheme.colors.isLight) R.drawable.streampay_logo_color else R.drawable.streampay_logo_white

    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        if (uruguayanSun) {
            UruguayanSun()
            Spacer(Modifier.width(10.dp))
        }
        Image(
            painter = painterResource(logo),
            contentDescription = stringResource(R.string.brand_name),
            contentScale = ContentScale.Fit,
            modifier =
                Modifier
                    .height(BRAND_HEIGHT)
                    .aspectRatio(BRAND_ASPECT)
                    .testTag("brand-logo"),
        )
    }
}

/**
 * The Sun of May, straight on the terminal background. At night the sun's dark outline would sink
 * into the background, so a soft glow of the theme's highlight colour sits behind it.
 */
@Composable
private fun UruguayanSun() {
    val colors = PosTheme.colors

    Box(
        modifier =
            Modifier
                .size(44.dp)
                .drawBehind {
                    if (!colors.isLight) {
                        drawCircle(
                            Brush.radialGradient(listOf(colors.highlight.copy(alpha = 0.32f), Color.Transparent)),
                            radius = size.maxDimension * 0.62f,
                        )
                    }
                }.popIn(spinDegrees = 360f),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            painter = painterResource(R.drawable.uruguay_sun),
            contentDescription = null,
            modifier = Modifier.fillMaxSize().testTag("uruguay-sun"),
        )
    }
}

/** Logo height that reads as a header next to the 48 dp settings button. */
private val BRAND_HEIGHT = 30.dp

/** Width to height of the trimmed logo pictures (714 x 144 px). */
private const val BRAND_ASPECT = 714f / 144f

/** ES · EN · RU pill; customers and cashiers can switch at any moment. */
@Composable
fun LanguageSwitcher(
    selected: AppLanguage,
    onSelect: (AppLanguage) -> Unit,
    modifier: Modifier = Modifier,
) {
    val description = stringResource(R.string.cd_language)

    SegmentedControl(
        options = AppLanguage.entries,
        selected = selected,
        label = AppLanguage::shortCode,
        onSelect = onSelect,
        modifier =
            modifier
                .width(132.dp)
                .semantics { contentDescription = description }
                .testTag("language-switcher"),
    )
}

/** Unmistakable marker of a demo build; demo results are not real payments. */
@Composable
fun DemoBadge(modifier: Modifier = Modifier) {
    val colors = PosTheme.colors

    Text(
        text = stringResource(R.string.demo_badge).uppercase(),
        style = PosTheme.type.label,
        color = colors.caution,
        modifier =
            modifier
                .border(1.dp, colors.caution, PosShapes.Badge)
                .padding(horizontal = 10.dp, vertical = 4.dp)
                .testTag("demo-badge"),
    )
}
