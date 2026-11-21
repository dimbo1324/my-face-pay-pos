package com.company.pos.ui.diagnostics

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.ProcessorDiagnostics
import com.company.pos.ai.Stage
import com.company.pos.ai.StageStats
import com.company.pos.data.network.ClockStatus
import com.company.pos.data.network.ConnectionCheck
import com.company.pos.data.network.ConnectionProblem
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.Currency
import com.company.pos.domain.Money
import com.company.pos.testing.RecordingFeedbackPlayer
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.TerminalTestHost
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class DiagnosticsScreenTest {
    @get:Rule
    val compose = createComposeRule()

    private var refreshed = 0
    private var closed = 0
    private var resetRequested = 0
    private var resetConfirmed = 0
    private var resetCancelled = 0

    private fun build(debug: Boolean = true) =
        BuildFacts("0.1.0-test", "gateway.test", gatewayCaConfigured = true, pinCount = 2, debug = debug)

    private fun state(
        debug: Boolean = true,
        clock: ClockStatus = ClockStatus.Unknown,
        connection: ConnectionCheck? = null,
        checking: Boolean = false,
        processor: ProcessorDiagnostics = ProcessorDiagnostics.NONE,
        unresolved: UnresolvedPayment? = null,
        resetStep: ResetStep = ResetStep.NONE,
        identity: Boolean = true,
        gatewayCa: Boolean = true,
    ) = DiagnosticsState(
        build = build(debug).copy(gatewayCaConfigured = gatewayCa),
        clientCertificatePresent = identity,
        clock = clock,
        connection = connection,
        checking = checking,
        processor = processor,
        unresolved = unresolved,
        resetStep = resetStep,
    )

    private fun show(
        state: DiagnosticsState,
        language: AppLanguage = AppLanguage.SPANISH_UY,
    ) {
        compose.setContent {
            TerminalTestHost(language, RecordingFeedbackPlayer()) {
                DiagnosticsScreen(
                    state = state,
                    actions =
                        DiagnosticsActions(
                            onRefresh = { refreshed++ },
                            onClose = { closed++ },
                            onRequestReset = { resetRequested++ },
                            onConfirmReset = { resetConfirmed++ },
                            onCancelReset = { resetCancelled++ },
                        ),
                )
            }
        }
    }

    private val unresolved = UnresolvedPayment("0a1b2c3d-4e5f", Money(125_050, Currency.UYU), 95)

    @Test
    fun `a fresh screen shows the build and that nothing has been measured`() {
        show(state())

        compose.onNodeWithText("0.1.0-test").assertExists()
        compose.onNodeWithText("gateway.test").assertExists()
        compose.onNodeWithText("sin medir").assertExists()
        compose.onNodeWithText("sin comprobar").assertExists()
        compose.onNodeWithText("aún no llegó ningún cuadro").assertExists()
        compose.onNodeWithText("sin datos").assertExists()
        compose.onNodeWithText("configurada en la compilación").assertExists()
    }

    @Test
    fun `a build without its own CA says that it trusts the system store`() {
        show(state(gatewayCa = false))

        compose.onNodeWithText("almacén del sistema").assertExists()
    }

    @Test
    fun `a wrong clock and a missing CA are spelled out`() {
        show(
            state(
                clock = ClockStatus.Skewed(300),
                connection = ConnectionCheck.Failed(ConnectionProblem.CERTIFICATE_NOT_TRUSTED),
                identity = false,
            ),
        )

        compose.onNodeWithText("DESAJUSTADO: 300 s").assertExists()
        compose.onNodeWithText("el certificado del servidor no es de confianza (falta la CA)").assertExists()
        // The identity, the detection model and the liveness model are all missing here.
        compose.onAllNodesWithText("no").assertCountEquals(3)
    }

    @Test
    fun `a clock in sync and a reachable gateway are shown with their numbers`() {
        show(state(clock = ClockStatus.InSync(2), connection = ConnectionCheck.Reachable(200, 42)))

        compose.onNodeWithText("en hora (2 s)").assertExists()
        compose.onNodeWithText("alcanzable, 42 ms").assertExists()
    }

    @Test
    fun `a gateway that answers with an error shows the status`() {
        show(state(connection = ConnectionCheck.Failed(ConnectionProblem.HTTP_STATUS, httpStatus = 503)))

        compose.onNodeWithText("el servidor respondió HTTP 503").assertExists()
    }

    @Test
    fun `every kind of failed connection has words of its own`() {
        val words = ConnectionProblem.entries.map { DiagnosticsTexts.problem(it) }

        assertEquals(ConnectionProblem.entries.size, words.toSet().size)
    }

    @Test
    fun `the models, the camera frame and the timings of the pipeline are listed`() {
        show(timedState())

        compose.onNodeWithText("640x480 format=35 rotation=90").assertExists()
        compose.onNodeWithText("convert: 8 ms (máx. 12)\ndetect: 95 ms (máx. 140)").assertExists()
    }

    @Test
    fun `the timings are written in the chosen language`() {
        show(timedState(), AppLanguage.RUSSIAN)

        compose.onNodeWithText("convert: 8 мс (макс. 12)\ndetect: 95 мс (макс. 140)").assertExists()
    }

    private fun timedState() =
        state(
            processor =
                ProcessorDiagnostics(
                    detectorLoaded = true,
                    livenessModelLoaded = false,
                    frameLayout = "640x480 format=35 rotation=90",
                    timings =
                        mapOf(
                            Stage.CONVERT to StageStats(30, 8f, 12f, 8f),
                            Stage.DETECT to StageStats(30, 95f, 140f, 90f),
                        ),
                ),
        )

    @Test
    fun `the buttons ask for a new check and close the screen`() {
        show(state())

        compose.onNodeWithTag("diagnostics-check").performScrollTo().performClick()
        compose.onNodeWithTag("diagnostics-close").performScrollTo().performClick()

        assertEquals(1, refreshed)
        assertEquals(1, closed)
    }

    @Test
    fun `a check that is running says so and cannot be started twice`() {
        show(state(checking = true))

        compose.onNodeWithText("Comprobando…").assertExists()
        compose.onNodeWithTag("diagnostics-check").performScrollTo().performClick()

        assertEquals(0, refreshed)
    }

    @Test
    fun `an unresolved sale is listed with a way to forget it that asks twice`() {
        show(state(unresolved = unresolved))

        compose.onNodeWithText("0a1b2c3d · UYU 125050 · hace 95 s").assertExists()
        compose.onNodeWithTag("diagnostics-reset").performScrollTo().performClick()

        assertEquals(1, resetRequested)
        assertEquals(0, resetConfirmed)
    }

    @Test
    fun `the second step warns that the customer may have paid and offers a confirmation or a retreat`() {
        show(state(unresolved = unresolved, resetStep = ResetStep.CONFIRMING))

        compose
            .onNodeWithText(
                "El cliente puede haber pagado. Verificá con el banco antes de olvidarlo.",
            ).assertExists()
        compose.onNodeWithTag("diagnostics-reset-confirm").performScrollTo().performClick()
        compose.onNodeWithTag("diagnostics-reset-cancel").performScrollTo().performClick()

        assertEquals(1, resetConfirmed)
        assertEquals(1, resetCancelled)
    }

    @Test
    fun `a release build offers no way to forget a sale even if one is waiting`() {
        show(state(debug = false, unresolved = unresolved))

        compose.onNodeWithText("0a1b2c3d · UYU 125050 · hace 95 s").assertExists()
        assertTrue(compose.onAllNodesWithTagCount("diagnostics-reset") == 0)
    }

    @Test
    fun `the screen speaks English and Russian too`() {
        show(state(clock = ClockStatus.Skewed(300)), AppLanguage.ENGLISH)

        compose.onNodeWithText("OFF: 300 s").assertExists()
    }

    private fun androidx.compose.ui.test.junit4.ComposeContentTestRule.onAllNodesWithTagCount(tag: String) =
        onAllNodes(
            androidx.compose.ui.test
                .hasTestTag(tag),
        ).fetchSemanticsNodes().size
}
