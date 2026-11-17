package com.company.pos.ui.enrollment

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.EnrollmentRefusal
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import com.company.pos.ui.payment.FaceHint
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class EnrollmentScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private val clicks = mutableListOf<String>()
    private var cameraShown = false

    private fun show(
        phase: EnrollmentPhase,
        language: AppLanguage = AppLanguage.SPANISH_UY,
    ) {
        compose.setContent {
            TerminalTestHost(language) {
                EnrollmentScreen(
                    phase = phase,
                    consentVersion = "demo-1",
                    actions =
                        EnrollmentActions(
                            onConfirmConsent = { clicks += "consent" },
                            onResend = { clicks += "resend" },
                            onStartOver = { clicks += "start over" },
                            onClose = { clicks += "close" },
                        ),
                    camera = { cameraShown = true },
                )
            }
        }
    }

    @Test
    fun `the consent step names the text version and starts the capture`() {
        show(EnrollmentPhase.Consent, AppLanguage.ENGLISH)

        compose.onNodeWithText("Text version: demo-1").assertExists()
        compose.onNodeWithTag("enrollment-camera").assertDoesNotExist()
        compose.onNodeWithTag("enrollment-consent").performClick()
        compose.onNodeWithTag("enrollment-close").performClick()

        assertEquals(listOf("consent", "close"), clicks)
    }

    @Test
    fun `the camera runs while the customer is guided and can be cancelled`() {
        show(EnrollmentPhase.Aligning(FaceHint.MOVE_CLOSER), AppLanguage.ENGLISH)

        compose.onNodeWithText("Move a little closer", substring = true, ignoreCase = true).assertExists()
        compose.onNodeWithTag("enrollment-cancel").performClick()

        assertEquals(true, cameraShown)
        assertEquals(listOf("start over"), clicks)
    }

    @Test
    fun `while sending nothing can be pressed and the camera is off`() {
        show(EnrollmentPhase.Sending, AppLanguage.RUSSIAN)

        compose.onNodeWithText("Регистрация…").assertExists()
        compose.onNodeWithTag("enrollment-close").assertDoesNotExist()
        compose.onNodeWithTag("enrollment-next").assertDoesNotExist()

        assertEquals(false, cameraShown)
    }

    @Test
    fun `a lost answer offers to send again`() {
        show(EnrollmentPhase.Unconfirmed, AppLanguage.ENGLISH)

        compose.onNodeWithText("Sending again is safe", substring = true).assertExists()
        compose.onNodeWithTag("enrollment-resend").performClick()

        assertEquals(listOf("resend"), clicks)
    }

    @Test
    fun `a result offers the next person`() {
        show(EnrollmentPhase.Enrolled("c4d5e6f7"), AppLanguage.RUSSIAN)

        compose.onNodeWithText("Зарегистрирован. Номер: …c4d5e6f7").assertExists()
        compose.onNodeWithTag("enrollment-next").performClick()

        assertEquals(listOf("start over"), clicks)
    }

    @Test
    fun `a refusal says why`() {
        show(EnrollmentPhase.Refused(EnrollmentRefusal.NOT_PERMITTED))

        compose.onNodeWithText("Este terminal no tiene permiso para registrar").assertExists()
    }
}
