package com.company.pos.testing

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import com.company.pos.domain.AccentPalette
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.ThemeMode
import com.company.pos.ui.feedback.Cue
import com.company.pos.ui.feedback.FeedbackPlayer
import com.company.pos.ui.feedback.LocalFeedback
import com.company.pos.ui.localization.LocalizedContent
import com.company.pos.ui.theme.PosTheme

/** Screen size of the NEW9220 terminal in portrait, used by every UI test. */
const val TERMINAL_QUALIFIERS = "w360dp-h640dp-xhdpi"

/** Wraps screen content the way the app does: language, theme and a feedback player. */
@Composable
fun TerminalTestHost(
    language: AppLanguage = AppLanguage.SPANISH_UY,
    feedback: FeedbackPlayer = RecordingFeedbackPlayer(),
    mode: ThemeMode = ThemeMode.DEFAULT,
    palette: AccentPalette = AccentPalette.DEFAULT,
    content: @Composable () -> Unit,
) {
    LocalizedContent(language) {
        PosTheme(mode, palette) {
            CompositionLocalProvider(LocalFeedback provides feedback, content = content)
        }
    }
}

class RecordingFeedbackPlayer : FeedbackPlayer {
    val played = mutableListOf<Cue>()
    var released = false
        private set

    override fun play(cue: Cue) {
        played += cue
    }

    override fun release() {
        released = true
    }
}
