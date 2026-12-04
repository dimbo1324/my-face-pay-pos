package com.company.pos.ui.terminal

import android.graphics.RectF
import androidx.camera.core.ImageProxy
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.company.pos.ai.PipelineResult
import com.company.pos.ai.ProcessorDiagnostics
import com.company.pos.ai.model.FaceBoundingBox
import com.company.pos.data.network.ConnectionCheck
import com.company.pos.data.network.ConnectionProbe
import com.company.pos.data.network.StaticClockMonitor
import com.company.pos.data.repository.EnrollmentAttempt
import com.company.pos.data.repository.EnrollmentRepository
import com.company.pos.domain.AppLanguage
import com.company.pos.domain.CameraLens
import com.company.pos.domain.Currency
import com.company.pos.domain.EnrollmentConsent
import com.company.pos.domain.EnrollmentOutcome
import com.company.pos.domain.FaceCapture
import com.company.pos.domain.Money
import com.company.pos.domain.PendingPayment
import com.company.pos.domain.SaleRequest
import com.company.pos.domain.TerminalSettings
import com.company.pos.testing.FixedWallClock
import com.company.pos.testing.InMemoryPendingPaymentStore
import com.company.pos.testing.InMemorySettingsStore
import com.company.pos.testing.RecordingFeedbackPlayer
import com.company.pos.testing.RecordingPayments
import com.company.pos.testing.RecordingRepository
import com.company.pos.testing.ScriptedFrameProcessor
import com.company.pos.testing.TERMINAL_QUALIFIERS
import com.company.pos.testing.passingReadiness
import com.company.pos.testing.testCapture
import com.company.pos.ui.diagnostics.BuildFacts
import com.company.pos.ui.diagnostics.DiagnosticsViewModel
import com.company.pos.ui.enrollment.EnrollmentViewModel
import com.company.pos.ui.feedback.Cue
import com.company.pos.ui.payment.PaymentTiming
import com.company.pos.ui.payment.PaymentViewModel
import com.company.pos.ui.readiness.ShiftReadinessViewModel
import io.mockk.mockk
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
@Config(qualifiers = TERMINAL_QUALIFIERS)
class TerminalAppTest {
    @get:Rule
    val compose = createComposeRule()

    private val store = InMemorySettingsStore()
    private val processor = ScriptedFrameProcessor()
    private val repository = RecordingRepository()
    private val payments = RecordingPayments()
    private val feedback = RecordingFeedbackPlayer()
    private val pendingStore = InMemoryPendingPaymentStore()
    private val terminal = TerminalViewModel(store, pendingStore)
    private val payment =
        PaymentViewModel(
            processor,
            repository,
            payments,
            pendingStore,
            FixedWallClock(),
            PaymentTiming(successHoldMs = 300, failureTimeoutMs = 300),
        )
    private val lenses = mutableListOf<CameraLens>()
    private var permissionRequests = 0
    private var frameSink: ((ImageProxy) -> Unit)? = null

    private fun show(
        granted: Boolean = true,
        diagnostics: DiagnosticsViewModel? = null,
        readiness: ShiftReadinessViewModel? = null,
        enrollment: EnrollmentViewModel? = null,
    ) {
        compose.setContent {
            TerminalApp(
                terminal = terminal,
                payment = payment,
                build = TerminalBuild(versionName = "9.9.9", demo = true),
                feedbackPlayer = feedback,
                cameraGranted = granted,
                onRequestCamera = { permissionRequests++ },
                diagnostics = diagnostics,
                readiness = readiness,
                enrollment = enrollment,
                camera = { lens, onFrame ->
                    lenses += lens
                    frameSink = onFrame
                },
            )
        }
    }

    private fun startCheckout() {
        listOf("4", "5", "00").forEach { compose.onNodeWithTag("key-$it").performClick() }
        compose.onNodeWithTag("charge").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("screen-checkout"))
    }

    @Test
    fun `without camera permission the explanation screen asks for it`() {
        show(granted = false)

        compose.onNodeWithText("Necesitamos acceso a la cámara").assertExists()
        compose.onNodeWithTag("permission-allow").performClick()

        assertEquals(1, permissionRequests)
    }

    @Test
    fun `charging opens the checkout with the chosen camera and cancelling returns`() {
        store.update { it.copy(cameraLens = CameraLens.BACK) }
        show()

        startCheckout()

        assertTrue(CameraLens.BACK in lenses)
        assertEquals(
            4_500L,
            payment.state.value.amount
                ?.minor,
        )

        compose.onNodeWithTag("checkout-cancel").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("screen-entry"))

        assertEquals(4_500L, terminal.state.value.amount.minor)
    }

    @Test
    fun `a paid checkout returns to a cleared amount`() {
        store.update { it.copy(smileRequired = false) }
        show()
        startCheckout()
        processor.enqueue(PipelineResult.Completed(testCapture()))

        payment.onFrame(mockk<ImageProxy>(relaxed = true))

        compose.waitUntilExactlyOneExists(hasTestTag("result-success"), timeoutMillis = 5_000)
        compose.waitUntilExactlyOneExists(hasTestTag("screen-entry"), timeoutMillis = 5_000)

        assertEquals(0L, terminal.state.value.amount.minor)
        assertEquals(1, repository.requests.size)
    }

    @Test
    fun `an unresolved sale reopens the checkout on start and is asked about under the same id`() {
        val unresolved =
            PendingPayment(SaleRequest("sale-earlier", "identification-earlier", Money(7_300, Currency.UYU)), 1L)
        val resumedStore = InMemoryPendingPaymentStore(unresolved)
        val resumedTerminal = TerminalViewModel(store, resumedStore)
        val resumedPayment =
            PaymentViewModel(
                processor,
                repository,
                payments,
                resumedStore,
                FixedWallClock(),
                PaymentTiming(successHoldMs = 300, failureTimeoutMs = 300),
            )

        compose.setContent {
            TerminalApp(
                terminal = resumedTerminal,
                payment = resumedPayment,
                build = TerminalBuild(versionName = "9.9.9", demo = true),
                feedbackPlayer = feedback,
                cameraGranted = true,
                onRequestCamera = {},
                camera = { _, _ -> },
            )
        }

        compose.waitUntilExactlyOneExists(hasTestTag("result-success"), timeoutMillis = 5_000)

        assertEquals(listOf(unresolved.request), payments.sales)
        assertTrue(repository.requests.isEmpty())
        assertEquals(null, resumedStore.pending.value)
    }

    @Test
    fun `face tracking reaches the screen`() {
        show()
        startCheckout()
        processor.enqueue(PipelineResult.FaceDetected(FaceBoundingBox(RectF(200f, 100f, 440f, 400f), 0.9f), 640, 480))

        payment.onFrame(mockk<ImageProxy>(relaxed = true))

        compose.waitUntilExactlyOneExists(hasText("¡Perfecto! Quedate quieto"), timeoutMillis = 5_000)
    }

    @Test
    fun `sound follows the setting`() {
        show()

        compose.onNodeWithTag("key-7").performClick()
        store.update { it.copy(soundEnabled = false) }
        compose.waitForIdle()
        compose.onNodeWithTag("key-8").performClick()

        assertEquals(listOf(Cue.TAP), feedback.played)
    }

    @Test
    fun `the shift readiness opens from the settings sheet, runs at once and closes`() {
        show(readiness = passingReadiness())

        compose.onNodeWithTag("open-settings").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("settings-sheet"))
        compose.onNodeWithTag("open-readiness").performScrollTo().performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("readiness-screen"))
        compose.waitUntilExactlyOneExists(hasText("Listo para el turno"))

        assertTrue(Cue.SUCCESS in feedback.played)

        compose.onNodeWithTag("readiness-close").performScrollTo().performClick()
        compose.waitUntilDoesNotExist(hasTestTag("readiness-screen"))
    }

    @Test
    fun `without a readiness model the settings sheet offers no readiness check`() {
        show()

        compose.onNodeWithTag("open-settings").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("settings-sheet"))
        compose.onNodeWithTag("open-readiness").assertDoesNotExist()
    }

    @Test
    fun `the diagnostics open from the settings sheet, check the connection and close`() {
        val probe =
            object : ConnectionProbe {
                var checks = 0

                override suspend fun check(): ConnectionCheck {
                    checks += 1

                    return ConnectionCheck.Reachable(200, 7)
                }
            }
        val diagnostics =
            DiagnosticsViewModel(
                BuildFacts("9.9.9", "gateway.test", gatewayCaConfigured = false, pinCount = 0, debug = true),
                { true },
                { ProcessorDiagnostics.NONE },
                probe,
                StaticClockMonitor(),
                pendingStore,
                FixedWallClock(),
            )

        show(diagnostics = diagnostics)

        compose.onNodeWithTag("open-settings").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("settings-sheet"))
        compose.onNodeWithTag("open-diagnostics").performScrollTo().performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("diagnostics-screen"))
        compose.waitUntilExactlyOneExists(hasText("alcanzable, 7 ms"))

        assertEquals(1, probe.checks)

        compose.onNodeWithTag("diagnostics-close").performScrollTo().performClick()
        compose.waitUntilDoesNotExist(hasTestTag("diagnostics-screen"))
    }

    @Test
    fun `the settings sheet and the diagnostics dialog speak the language chosen in the app`() {
        val diagnostics =
            DiagnosticsViewModel(
                BuildFacts("9.9.9", "gateway.test", gatewayCaConfigured = false, pinCount = 0, debug = true),
                { true },
                { ProcessorDiagnostics.NONE },
                object : ConnectionProbe {
                    override suspend fun check(): ConnectionCheck = ConnectionCheck.Reachable(200, 7)
                },
                StaticClockMonitor(),
                pendingStore,
                FixedWallClock(),
            )

        store.update { it.copy(language = AppLanguage.RUSSIAN) }
        show(diagnostics = diagnostics)

        compose.onNodeWithTag("open-settings").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("settings-sheet"))
        compose.onNodeWithText("Настройки терминала").assertExists()
        compose.onNodeWithTag("open-diagnostics").performScrollTo().performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("diagnostics-screen"))
        compose.onNodeWithText("Диагностика терминала").assertExists()
        compose.waitUntilExactlyOneExists(hasText("доступен, 7 мс"))
    }

    @Test
    fun `the operator enrolls a person from the settings sheet of a debug build`() {
        val attempts = mutableListOf<EnrollmentAttempt>()
        val enrollments =
            object : EnrollmentRepository {
                override suspend fun enroll(
                    capture: FaceCapture,
                    consent: EnrollmentConsent,
                    attempt: EnrollmentAttempt,
                ): EnrollmentOutcome {
                    attempts += attempt

                    return EnrollmentOutcome.Enrolled(RecordingRepository.USER_ID)
                }
            }
        val enrollment = EnrollmentViewModel(processor, enrollments, FixedWallClock(), "demo-1")

        show(enrollment = enrollment)

        compose.onNodeWithTag("open-settings").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("settings-sheet"))
        compose.onNodeWithTag("open-enrollment").performScrollTo().performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("enrollment-screen"))
        compose.onNodeWithText("Versión del texto: demo-1").assertExists()
        compose.onNodeWithTag("enrollment-consent").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("enrollment-camera"))
        compose.waitUntil(timeoutMillis = 5_000) { frameSink != null }

        processor.enqueue(PipelineResult.Completed(testCapture()))
        compose.runOnIdle { frameSink!!.invoke(mockk(relaxed = true)) }
        compose.waitUntilExactlyOneExists(hasText("Registrado. Referencia: …c4d5e6f7"), timeoutMillis = 5_000)

        assertEquals(1, attempts.size)

        compose.onNodeWithTag("enrollment-close").performClick()
        compose.waitUntilDoesNotExist(hasTestTag("enrollment-screen"))
    }

    @Test
    fun `without an enrollment model the settings sheet offers no enrollment`() {
        show()

        compose.onNodeWithTag("open-settings").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("settings-sheet"))
        compose.onNodeWithTag("open-diagnostics").assertExists()
        compose.onNodeWithTag("open-enrollment").assertDoesNotExist()
    }

    @Test
    fun `a debug build can turn the smile off and choose its sensitivity`() {
        show()

        compose.onNodeWithTag("open-settings").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("settings-sheet"))
        compose.onNodeWithTag("toggle-smile").performScrollTo().performClick()
        compose.onNodeWithText("Alta").performScrollTo().performClick()
        compose.waitForIdle()

        assertEquals(false, store.settings.value.smileRequired)
        assertEquals(com.company.pos.domain.SmileSensitivity.HIGH, store.settings.value.smileSensitivity)
    }

    @Test
    fun `a debug build can switch on the demo receipt, which starts off`() {
        show()

        compose.onNodeWithTag("open-settings").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("settings-sheet"))

        assertEquals(false, store.settings.value.printDemoReceipt)

        compose.onNodeWithTag("toggle-print-receipt").performScrollTo().performClick()
        compose.waitForIdle()

        assertEquals(true, store.settings.value.printDemoReceipt)
    }

    @Test
    fun `an identified customer is asked to smile before the charge`() {
        store.update { it.copy(paymentFlow = com.company.pos.domain.PaymentFlow.TWO_STEP) }
        show()
        startCheckout()
        processor.enqueue(PipelineResult.Completed(testCapture()))

        payment.onFrame(mockk<ImageProxy>(relaxed = true))

        compose.waitUntilExactlyOneExists(hasText("Sonreí para pagar"), timeoutMillis = 5_000)

        assertEquals(emptyList<com.company.pos.domain.SaleRequest>(), payments.sales)
    }

    @Test
    fun `the settings sheet changes preferences and closes`() {
        show()

        compose.onNodeWithTag("open-settings").performClick()
        compose.waitUntilExactlyOneExists(hasTestTag("settings-sheet"))
        compose.onNodeWithText("Ajustes del terminal").assertExists()
        compose.onNodeWithText("Español").assertExists()
        compose.onNodeWithText("English").performClick()
        compose.waitUntilExactlyOneExists(hasText("Terminal settings"))
        compose.onNodeWithText("Rear").performClick()
        compose.onNodeWithText("USD").performClick()
        compose.onNodeWithTag("toggle-sound").performScrollTo().performClick()
        compose.onNodeWithTag("toggle-voice").performScrollTo().performClick()
        compose.onNodeWithTag("toggle-face-frame").performScrollTo().performClick()
        compose.onNodeWithText("Version 9.9.9").assertExists()
        compose.onNodeWithTag("settings-done").performScrollTo().performClick()
        compose.waitUntilDoesNotExist(hasTestTag("settings-sheet"))

        assertEquals(
            TerminalSettings(
                AppLanguage.ENGLISH,
                com.company.pos.domain.Currency.USD,
                soundEnabled = false,
                voicePrompt = false,
                cameraLens = CameraLens.BACK,
                showFaceFrame = true,
            ),
            store.settings.value,
        )
    }
}
