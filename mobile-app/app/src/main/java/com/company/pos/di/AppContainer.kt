package com.company.pos.di

import android.content.Context
import com.company.pos.BuildConfig
import com.company.pos.ai.BiometricPipeline
import com.company.pos.ai.FaceFrameProcessor
import com.company.pos.data.api.TerminalApi
import com.company.pos.data.device.AndroidSoundProbe
import com.company.pos.data.device.Camera2Probe
import com.company.pos.data.network.ApiClient
import com.company.pos.data.network.ApiConfig
import com.company.pos.data.network.CertificatePins
import com.company.pos.data.network.ClockMonitor
import com.company.pos.data.network.DeviceTls
import com.company.pos.data.network.GatewayAdmissionProbe
import com.company.pos.data.network.GatewayCa
import com.company.pos.data.network.GatewayClockMonitor
import com.company.pos.data.network.GatewayConnectionProbe
import com.company.pos.data.network.KeystoreTerminalCertificate
import com.company.pos.data.network.NonceGenerator
import com.company.pos.data.network.SecureNonceGenerator
import com.company.pos.data.network.SystemWallClock
import com.company.pos.data.network.WallClock
import com.company.pos.data.pending.PendingPaymentStore
import com.company.pos.data.pending.SharedPreferencesPendingPaymentStore
import com.company.pos.data.printer.AndroidReceiptLabels
import com.company.pos.data.printer.DemoReceiptDesk
import com.company.pos.data.printer.NewPosReceiptPrinter
import com.company.pos.data.repository.EnrollmentRepository
import com.company.pos.data.repository.GatewayEnrollmentRepository
import com.company.pos.data.repository.GatewayIdentificationRepository
import com.company.pos.data.repository.GatewayPaymentRepository
import com.company.pos.data.repository.IdentificationRepository
import com.company.pos.data.repository.PaymentRepository
import com.company.pos.data.settings.SettingsStore
import com.company.pos.data.settings.SharedPreferencesSettingsStore
import com.company.pos.domain.ApprovedSaleListener
import com.company.pos.domain.ClassicPaymentHook
import com.company.pos.domain.StandardFlowPayment
import com.company.pos.fx.ExchangeRateFeed
import com.company.pos.fx.ExchangeRatesApi
import com.company.pos.fx.GatewayExchangeRateSource
import com.company.pos.ui.diagnostics.BuildFacts
import com.company.pos.ui.diagnostics.DiagnosticsViewModel
import com.company.pos.ui.enrollment.EnrollmentViewModel
import com.company.pos.ui.feedback.TextToSpeechVoicePrompter
import com.company.pos.ui.feedback.VoicePrompter
import com.company.pos.ui.practice.PracticeViewModel
import com.company.pos.ui.readiness.ReadinessProbes
import com.company.pos.ui.readiness.ShiftReadinessViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import okhttp3.HttpUrl.Companion.toHttpUrl

/** Build-time configuration of one terminal build. */
data class AppConfig(
    val backendUrl: String,
    val certificatePins: List<String>,
    val connectTimeoutMs: Long,
    val callTimeoutMs: Long,
    val isDebug: Boolean,
    val versionName: String,
    val gatewayCaPem: String = "",
    /** The store named on the demo receipt (D-55); the Gradle property `storeName`. */
    val storeName: String = "FacePay Demo",
) {
    init {
        require(storeName.isNotBlank()) { "The store name for the receipt must not be blank" }
        require(isDebug || backendUrl.startsWith("https://")) { "A release build talks to the gateway over HTTPS only" }
        CertificatePins.requireValid(certificatePins)
        GatewayCa.requireValid(gatewayCaPem)
        require(isDebug || certificatePins.isNotEmpty()) { "A release build needs the gateway certificate pins" }
    }

    companion object {
        fun fromBuildConfig(): AppConfig =
            AppConfig(
                backendUrl = BuildConfig.BACKEND_URL,
                certificatePins =
                    BuildConfig.CERTIFICATE_PINS
                        .split(',')
                        .map(String::trim)
                        .filter(String::isNotEmpty),
                connectTimeoutMs = BuildConfig.CONNECT_TIMEOUT_MS,
                callTimeoutMs = BuildConfig.CALL_TIMEOUT_MS,
                isDebug = BuildConfig.DEBUG,
                versionName = BuildConfig.VERSION_NAME,
                gatewayCaPem = BuildConfig.GATEWAY_CA_PEM,
                storeName = BuildConfig.STORE_NAME,
            )
    }
}

/** Manual dependency container; one per process, owned by `PosApplication`. */
class AppContainer(
    private val context: Context,
    val config: AppConfig,
) {
    val settingsStore: SettingsStore by lazy {
        SharedPreferencesSettingsStore(
            context.getSharedPreferences(SharedPreferencesSettingsStore.FILE_NAME, Context.MODE_PRIVATE),
        )
    }

    private val apiClient: ApiClient by lazy {
        ApiClient(
            ApiConfig(
                baseUrl = config.backendUrl,
                userAgent = "FacePay-POS/${config.versionName}",
                connectTimeoutMs = config.connectTimeoutMs,
                callTimeoutMs = config.callTimeoutMs,
                certificatePins = config.certificatePins,
                requireClientCertificate = !config.isDebug,
                gatewayCaPem = config.gatewayCaPem,
            ),
        )
    }

    private val terminalApi: TerminalApi by lazy { apiClient.terminalApi }

    val wallClock: WallClock by lazy { SystemWallClock() }

    private val nonceGenerator: NonceGenerator by lazy { SecureNonceGenerator() }

    /** Exchange-rate hint (D-48): the rate table the amount screen shows conversions from. */
    val exchangeRates: ExchangeRateFeed by lazy {
        ExchangeRateFeed(
            source =
                GatewayExchangeRateSource(
                    api = apiClient.create(ExchangeRatesApi::class.java),
                    clock = wallClock,
                    nonces = nonceGenerator,
                ),
            clock = wallClock,
        )
    }

    val identificationRepository: IdentificationRepository by lazy {
        GatewayIdentificationRepository(terminalApi, wallClock, nonceGenerator)
    }

    val paymentRepository: PaymentRepository by lazy {
        GatewayPaymentRepository(terminalApi, wallClock, nonceGenerator)
    }

    private val enrollmentRepository: EnrollmentRepository by lazy {
        GatewayEnrollmentRepository(terminalApi, wallClock, nonceGenerator)
    }

    val pendingPaymentStore: PendingPaymentStore by lazy {
        SharedPreferencesPendingPaymentStore(
            context.getSharedPreferences(SharedPreferencesPendingPaymentStore.FILE_NAME, Context.MODE_PRIVATE),
        )
    }

    /** How far the terminal clock is from the gateway's; measured at start and before every checkout. */
    val clockMonitor: ClockMonitor by lazy { GatewayClockMonitor(terminalApi, wallClock) }

    val classicPayment: ClassicPaymentHook by lazy { StandardFlowPayment() }

    val faceProcessor: FaceFrameProcessor by lazy {
        BiometricPipeline(context) { settingsStore.settings.value.detectorInputSize(config.isDebug) }
    }

    /** Work that outlives a screen, such as printing a receipt after the checkout closed. */
    private val backgroundScope: CoroutineScope by lazy { CoroutineScope(SupervisorJob() + Dispatchers.Default) }

    /** Prints the demo receipt of an approved sale when a debug build's settings ask for it (D-55). */
    val demoReceipts: ApprovedSaleListener by lazy {
        DemoReceiptDesk(
            settings = { settingsStore.settings.value },
            debugBuild = config.isDebug,
            store = config.storeName,
            labels = AndroidReceiptLabels(context)::labels,
            printer = NewPosReceiptPrinter(),
            clock = wallClock,
            scope = backgroundScope,
        )
    }

    /** A new speech prompter on the application context; its owner releases it. */
    fun newVoicePrompter(): VoicePrompter = TextToSpeechVoicePrompter(context)

    /** Builds the operator enrollment model; the screen exists in debug builds only. */
    fun newEnrollment(): EnrollmentViewModel =
        EnrollmentViewModel(
            processor = faceProcessor,
            enrollments = enrollmentRepository,
            clock = wallClock,
            consentVersion = ENROLLMENT_CONSENT_VERSION,
        )

    /**
     * Builds the practice mode: the camera and the face guidance without a payment, the server
     * asked to identify only; the screen exists in debug builds only.
     */
    fun newPractice(): PracticeViewModel =
        PracticeViewModel(
            processor = faceProcessor,
            identifications = identificationRepository,
        )

    /** Builds the model behind the diagnostics screen; the screen exists in debug builds only. */
    fun newDiagnostics(): DiagnosticsViewModel =
        DiagnosticsViewModel(
            build =
                BuildFacts(
                    versionName = config.versionName,
                    gatewayHost = runCatching { config.backendUrl.toHttpUrl().host }.getOrDefault(config.backendUrl),
                    gatewayCaConfigured = config.gatewayCaPem.isNotBlank(),
                    pinCount = config.certificatePins.size,
                    debug = config.isDebug,
                ),
            identityPresent = DeviceTls::hasIdentity,
            processor = { faceProcessor.diagnostics() },
            connection = GatewayConnectionProbe(terminalApi),
            clockMonitor = clockMonitor,
            pendingPayments = pendingPaymentStore,
            wallClock = wallClock,
        )

    /** Builds the model behind the shift-readiness screen; it exists in every build. */
    fun newShiftReadiness(): ShiftReadinessViewModel =
        ShiftReadinessViewModel(
            probes =
                ReadinessProbes(
                    connection = GatewayConnectionProbe(terminalApi),
                    certificate = KeystoreTerminalCertificate,
                    admission =
                        GatewayAdmissionProbe(
                            api = apiClient.create(ExchangeRatesApi::class.java),
                            clock = wallClock,
                            nonces = nonceGenerator,
                        ),
                    clock = clockMonitor,
                    camera = Camera2Probe(context),
                    models = faceProcessor::selfTest,
                    sound = AndroidSoundProbe(context),
                ),
            settings = { settingsStore.settings.value },
            wallClock = wallClock,
        )

    companion object {
        /**
         * Version of the consent text the operator reads to the customer. The text itself is not
         * approved yet (a lawyer's task, audit item G-41); this name says so in every audit event.
         */
        const val ENROLLMENT_CONSENT_VERSION = "demo-unapproved-1"
    }
}
