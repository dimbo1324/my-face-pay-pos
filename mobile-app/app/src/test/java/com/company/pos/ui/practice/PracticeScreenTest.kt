package com.company.pos.ui.practice

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.smile.SmileMeter
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.RefusalReason
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import com.company.pos.ui.payment.FaceBox
import com.company.pos.ui.payment.FaceHint
import com.company.pos.ui.payment.FaceTracking
import com.company.pos.ui.payment.FrameSpec
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class PracticeScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val switches = mutableListOf<Boolean>()
    private var closed = 0
    private val face = FaceTracking(FaceBox(120f, 150f, 360f, 470f), FrameSpec(480, 640, mirrored = true))

    private fun show(
        state: PracticeUiState,
        language: AppLanguage = AppLanguage.RUSSIAN,
    ) {
        compose.setContent {
            TerminalTestHost(language) {
                PracticeScreen(
                    state = state,
                    onServerCheck = { switches += it },
                    onClose = { closed++ },
                    camera = {},
                )
            }
        }
    }

    @Test
    fun `a confirmed smile and a recognised face are said in plain words`() {
        show(
            PracticeUiState(
                face = face,
                who = PracticeFace.ONE,
                smile = SmileMeter.CONFIRMED,
                smileStatus = PracticeSmile.CONFIRMED,
                check = PracticeCheck.Matched("c4d5e6f7"),
                framesPerSecond = 3.7f,
            ),
        )

        compose.onNodeWithText("найдено").assertExists()
        compose.onNodeWithText("определена!").assertExists()
        compose.onNodeWithText("узнан · …c4d5e6f7").assertExists()
        compose.onNodeWithTag("debug-face-box").assertExists()
        compose.onNodeWithTag("practice-fps").assertExists()
    }

    @Test
    fun `nobody in front of the camera and a refused photo are lines, not a result screen`() {
        show(PracticeUiState(check = PracticeCheck.Refused(RefusalReason.LIVENESS)))

        compose.onNodeWithText("не найдено").assertExists()
        compose.onNodeWithText("нет лица").assertExists()
        compose.onNodeWithText("живость не пройдена").assertExists()
        compose.onNodeWithTag("result-failure").assertDoesNotExist()
        compose.onNodeWithTag("result-success").assertDoesNotExist()
    }

    @Test
    fun `guidance and the smile progress show while the face is placed`() {
        show(
            PracticeUiState(
                face = face,
                who = PracticeFace.ONE,
                hint = FaceHint.MOVE_CLOSER,
                smile = SmileMeter(level = 0.6f, hold = 0f),
                smileStatus = PracticeSmile.WAITING,
            ),
            language = AppLanguage.ENGLISH,
        )

        compose.onNodeWithText("not detected · 60% of the threshold").assertExists()
        compose.onNodeWithText("waiting for a good frame").assertExists()
    }

    @Test
    fun `the server check can be switched and the practice closed`() {
        show(PracticeUiState())

        compose.onNodeWithTag("practice-server-switch").performClick()
        compose.onNodeWithTag("practice-close").performClick()

        assertEquals(listOf(false), switches)
        assertEquals(1, closed)
    }
}
