package com.company.pos.domain

import androidx.compose.runtime.Immutable

/** Which physical camera faces the customer. */
enum class CameraLens {
    FRONT,
    BACK,
    ;

    /** Front-camera analysis frames are not mirrored by CameraX, the preview is. */
    val mirrorsPreview: Boolean
        get() = this == FRONT

    companion object {
        val DEFAULT: CameraLens = FRONT

        fun fromName(name: String?): CameraLens = entries.firstOrNull { it.name == name } ?: DEFAULT
    }
}

/**
 * How broad a smile confirms a payment: the share by which the mouth must widen against the
 * neutral face. Uncalibrated until measured on the terminal (stage S8).
 */
enum class SmileSensitivity(
    val widening: Float,
) {
    /** Needs a broad smile; the default until the thresholds are calibrated. */
    LOW(0.20f),
    MEDIUM(0.14f),

    /** A light smile is enough. */
    HIGH(0.09f),
    ;

    companion object {
        val DEFAULT: SmileSensitivity = LOW

        fun fromName(name: String?): SmileSensitivity = entries.firstOrNull { it.name == name } ?: DEFAULT
    }
}

/**
 * Whether a payment waits for the customer's smile, and how broad it must be (decision D-31).
 * Only a debug build may turn it off; [RELEASE] is what every release build uses.
 */
data class SmileCheck(
    val required: Boolean = true,
    val sensitivity: SmileSensitivity = SmileSensitivity.DEFAULT,
    /** How long the mouth must stay above the threshold before the smile counts (decision D-54). */
    val holdMs: Long = DEFAULT_HOLD_SECONDS * MILLIS_PER_SECOND,
) {
    init {
        require(holdMs > 0) { "the smile hold must be positive" }
    }

    companion object {
        /** The hold of every release build; a debug build may choose within [HOLD_SECONDS]. */
        const val DEFAULT_HOLD_SECONDS = 1

        /** The holds the debug settings offer, in whole seconds. */
        val HOLD_SECONDS: IntRange = 1..5

        val RELEASE = SmileCheck()

        private const val MILLIS_PER_SECOND = 1_000L

        /** A stored value outside [HOLD_SECONDS] falls back to the default. */
        fun holdSecondsOrDefault(seconds: Int): Int = if (seconds in HOLD_SECONDS) seconds else DEFAULT_HOLD_SECONDS

        fun holdMillis(seconds: Int): Long = holdSecondsOrDefault(seconds) * MILLIS_PER_SECOND
    }
}

/**
 * How a face payment is collected (decision D-54). [ONE_STEP] looks for the face and the smile in
 * one live session while the server identifies; [TWO_STEP] is the earlier flow: identify first,
 * then ask for the smile. Only a debug build may choose [TWO_STEP].
 */
enum class PaymentFlow {
    ONE_STEP,
    TWO_STEP,
    ;

    companion object {
        val DEFAULT: PaymentFlow = ONE_STEP

        fun fromName(name: String?): PaymentFlow = entries.firstOrNull { it.name == name } ?: DEFAULT
    }
}

/**
 * The square input of the on-device face detector. A smaller one is faster on the terminal and gives
 * coarser landmarks. Only a debug build may leave [DEFAULT_SIZE].
 */
object DetectorInput {
    const val DEFAULT_SIZE = 320
    const val FULL_SIZE = 640

    /** The sizes the debug settings offer; each has its own model file. */
    val SIZES: List<Int> = listOf(DEFAULT_SIZE, FULL_SIZE)

    /** A stored value outside [SIZES] falls back to the default. */
    fun sizeOrDefault(size: Int): Int = if (size in SIZES) size else DEFAULT_SIZE
}

/** Cashier-controlled terminal preferences, persisted across restarts. */
@Immutable
data class TerminalSettings(
    val language: AppLanguage = AppLanguage.DEFAULT,
    val currency: Currency = Currency.DEFAULT,
    val soundEnabled: Boolean = true,
    /** Says "smile to pay" aloud, for a customer who faces the back camera and not the screen. */
    val voicePrompt: Boolean = true,
    val cameraLens: CameraLens = CameraLens.DEFAULT,
    val showFaceFrame: Boolean = false,
    val smileRequired: Boolean = true,
    val smileSensitivity: SmileSensitivity = SmileSensitivity.DEFAULT,
    /** Debug builds only: the smile hold in seconds, within [SmileCheck.HOLD_SECONDS]. */
    val smileHoldSeconds: Int = SmileCheck.DEFAULT_HOLD_SECONDS,
    /** Debug builds only: one or two steps; a release build always takes one. */
    val paymentFlow: PaymentFlow = PaymentFlow.DEFAULT,
    /** Debug builds only: the detector input in pixels, one of [DetectorInput.SIZES]. */
    val detectorInputSize: Int = DetectorInput.DEFAULT_SIZE,
    /** Debug builds only: print a demo receipt after an approval (D-55); off by default. */
    val printDemoReceipt: Boolean = false,
    val themeMode: ThemeMode = ThemeMode.DEFAULT,
    /** The approximate amount in other currencies under the amount (D-48); on by default. */
    val showExchangeHint: Boolean = true,
    val accent: AccentPalette = AccentPalette.DEFAULT,
) {
    /** A nod to home: the amount stands on the Uruguayan flag with the Uruguayan Spanish and the peso. */
    val uruguayanTouch: Boolean
        get() = language == AppLanguage.SPANISH_UY && currency == Currency.UYU

    /** The smile rule this build applies: a release build ignores the debug-only switch and hold. */
    fun smileCheck(debugBuild: Boolean): SmileCheck =
        if (debugBuild) {
            SmileCheck(smileRequired, smileSensitivity, SmileCheck.holdMillis(smileHoldSeconds))
        } else {
            SmileCheck(sensitivity = smileSensitivity)
        }

    /** The payment flow this build applies: a release build always takes one step. */
    fun paymentFlow(debugBuild: Boolean): PaymentFlow = if (debugBuild) paymentFlow else PaymentFlow.DEFAULT

    /** The detector input this build applies: a release build always takes the default. */
    fun detectorInputSize(debugBuild: Boolean): Int =
        if (debugBuild) DetectorInput.sizeOrDefault(detectorInputSize) else DetectorInput.DEFAULT_SIZE

    /** Whether this build prints the demo receipt: a release build never does. */
    fun printsDemoReceipt(debugBuild: Boolean): Boolean = debugBuild && printDemoReceipt
}
