package com.company.pos.domain

import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class ContextViewTest {
    @Test
    fun `a wide view needs bytes and a size the gateway accepts`() {
        ContextView(byteArrayOf(1), 1, 512)

        for ((bytes, width, height) in listOf(
            Triple(ByteArray(0), 10, 10),
            Triple(byteArrayOf(1), 0, 10),
            Triple(byteArrayOf(1), 10, 513),
        )) {
            assertTrue(runCatching { ContextView(bytes, width, height) }.isFailure)
        }
    }

    @Test
    fun `neither the view nor the capture prints its pixels`() {
        val view = ContextView(byteArrayOf(9, 9, 9, 9), 320, 240)
        val capture =
            FaceCapture(ByteArray(FaceCapture.CROP_BYTES), QualityScores(0.9f, 120f), LivenessHint.UNAVAILABLE, view)

        assertEquals("ContextView(320x240, bytes=4)", view.toString())
        assertEquals("FaceCapture(bytes=37632, context=ContextView(320x240, bytes=4))", capture.toString())
    }
}

class SmileCheckTest {
    @Test
    fun `only a debug build may turn the smile off, the sensitivity applies everywhere`() {
        val off = TerminalSettings(smileRequired = false, smileSensitivity = SmileSensitivity.HIGH)

        assertEquals(
            SmileCheck(required = false, sensitivity = SmileSensitivity.HIGH),
            off.smileCheck(debugBuild = true),
        )
        assertEquals(
            SmileCheck(required = true, sensitivity = SmileSensitivity.HIGH),
            off.smileCheck(debugBuild = false),
        )
        assertEquals(SmileCheck(), SmileCheck.RELEASE)
    }

    @Test
    fun `an unknown sensitivity name falls back to the default`() {
        assertEquals(SmileSensitivity.LOW, SmileSensitivity.DEFAULT)
        assertEquals(SmileSensitivity.LOW, SmileSensitivity.fromName(null))
        assertEquals(SmileSensitivity.LOW, SmileSensitivity.fromName("LOUD"))
        assertEquals(SmileSensitivity.LOW, SmileSensitivity.fromName("LOW"))
        assertTrue(SmileSensitivity.LOW.widening > SmileSensitivity.HIGH.widening)
    }

    @Test
    fun `a debug build holds the smile for the chosen seconds, a release build for one`() {
        val slow = TerminalSettings(smileHoldSeconds = 3)

        assertEquals(3_000L, slow.smileCheck(debugBuild = true).holdMs)
        assertEquals(1_000L, slow.smileCheck(debugBuild = false).holdMs)
        assertEquals(1_000L, SmileCheck.RELEASE.holdMs)
        assertEquals(1..5, SmileCheck.HOLD_SECONDS)
    }

    @Test
    fun `a hold outside one to five seconds falls back to one`() {
        assertEquals(1_000L, TerminalSettings(smileHoldSeconds = 0).smileCheck(debugBuild = true).holdMs)
        assertEquals(1_000L, TerminalSettings(smileHoldSeconds = 6).smileCheck(debugBuild = true).holdMs)
        assertEquals(5_000L, TerminalSettings(smileHoldSeconds = 5).smileCheck(debugBuild = true).holdMs)
        assertEquals(1, SmileCheck.holdSecondsOrDefault(-3))
    }

    @Test(expected = IllegalArgumentException::class)
    fun `a hold that is not positive is refused`() {
        SmileCheck(holdMs = 0L)
    }

    @Test
    fun `only a debug build may take two steps`() {
        val twoSteps = TerminalSettings(paymentFlow = PaymentFlow.TWO_STEP)

        assertEquals(PaymentFlow.TWO_STEP, twoSteps.paymentFlow(debugBuild = true))
        assertEquals(PaymentFlow.ONE_STEP, twoSteps.paymentFlow(debugBuild = false))
        assertEquals(PaymentFlow.ONE_STEP, TerminalSettings().paymentFlow(debugBuild = true))
    }

    @Test
    fun `the detector input is 320 by default and only a debug build may choose another`() {
        val full = TerminalSettings(detectorInputSize = 640)

        assertEquals(320, TerminalSettings().detectorInputSize(debugBuild = true))
        assertEquals(640, full.detectorInputSize(debugBuild = true))
        assertEquals(320, full.detectorInputSize(debugBuild = false))
        assertEquals(listOf(320, 640), DetectorInput.SIZES)
        assertEquals(320, TerminalSettings(detectorInputSize = 480).detectorInputSize(debugBuild = true))
        assertEquals(320, DetectorInput.sizeOrDefault(-1))
    }

    @Test
    fun `the demo receipt is off by default and printed by a debug build only`() {
        val on = TerminalSettings(printDemoReceipt = true)

        assertFalse(TerminalSettings().printDemoReceipt)
        assertFalse(TerminalSettings().printsDemoReceipt(debugBuild = true))
        assertTrue(on.printsDemoReceipt(debugBuild = true))
        assertFalse(on.printsDemoReceipt(debugBuild = false))
    }

    @Test
    fun `an unknown flow name falls back to one step`() {
        assertEquals(PaymentFlow.ONE_STEP, PaymentFlow.DEFAULT)
        assertEquals(PaymentFlow.ONE_STEP, PaymentFlow.fromName(null))
        assertEquals(PaymentFlow.ONE_STEP, PaymentFlow.fromName("THREE_STEP"))
        assertEquals(PaymentFlow.TWO_STEP, PaymentFlow.fromName("TWO_STEP"))
    }
}

class CurrencyTest {
    @Test
    fun `peso is the default and uses the Uruguayan symbol`() {
        assertEquals(Currency.UYU, Currency.DEFAULT)
        assertEquals("$", Currency.UYU.symbol)
        assertEquals("US$", Currency.USD.symbol)
        assertEquals(100L, Currency.USD.minorPerMajor)
    }

    @Test
    fun `unknown or missing codes fall back to the default`() {
        assertEquals(Currency.USD, Currency.fromCode("USD"))
        assertEquals(Currency.UYU, Currency.fromCode("EUR"))
        assertEquals(Currency.UYU, Currency.fromCode(null))
    }

    @Test
    fun `the rouble and the conventional unit are in the list`() {
        assertEquals(Currency.RUB, Currency.fromCode("RUB"))
        assertEquals("₽", Currency.RUB.symbol)
        assertEquals(Currency.XXX, Currency.fromCode("XXX"))
        assertTrue(Currency.XXX.conventional)
        assertEquals(listOf(Currency.XXX), Currency.entries.filter { it.conventional })
    }

    @Test
    fun `every code is a distinct three-letter ISO code`() {
        val codes = Currency.entries.map { it.code }

        assertEquals(codes.size, codes.toSet().size)
        assertTrue(codes.all { code -> code.length == 3 && code.all { it in 'A'..'Z' } })
    }
}

class MoneyTest {
    @Test
    fun `splits minor units into major and fraction`() {
        val money = Money(125_050, Currency.UYU)

        assertEquals(1_250L, money.major)
        assertEquals(50L, money.fraction)
        assertFalse(money.isZero)
        assertTrue(Money.zero(Currency.USD).isZero)
    }

    @Test(expected = IllegalArgumentException::class)
    fun `negative amounts are rejected`() {
        Money(-1, Currency.UYU)
    }
}

class AppLanguageTest {
    @Test
    fun `Uruguayan Spanish is the default`() {
        assertEquals(AppLanguage.SPANISH_UY, AppLanguage.DEFAULT)
        assertEquals(Locale.forLanguageTag("es-UY"), AppLanguage.SPANISH_UY.locale)
        assertEquals("ES", AppLanguage.SPANISH_UY.shortCode)
        assertEquals("RU", AppLanguage.RUSSIAN.shortCode)
    }

    @Test
    fun `tags round-trip and unknown tags fall back`() {
        AppLanguage.entries.forEach { assertSame(it, AppLanguage.fromTag(it.tag)) }
        assertSame(AppLanguage.SPANISH_UY, AppLanguage.fromTag("de"))
        assertSame(AppLanguage.SPANISH_UY, AppLanguage.fromTag(null))
    }
}

class MoneyFormatterTest {
    private val amount = Money(123_456_789, Currency.UYU)

    @Test
    fun `Spanish groups with dots and uses a decimal comma`() {
        val formatted = MoneyFormatter(AppLanguage.SPANISH_UY).format(amount)

        assertEquals("$", formatted.symbol)
        assertEquals("1.234.567", formatted.whole)
        assertEquals(",89", formatted.fraction)
        assertEquals("$ 1.234.567,89", formatted.full)
    }

    @Test
    fun `English groups with commas and uses a decimal point`() {
        val formatted = MoneyFormatter(AppLanguage.ENGLISH).format(Money(125_050, Currency.USD))

        assertEquals("US$ 1,250.50", formatted.full)
    }

    @Test
    fun `Russian groups with a narrow no-break space`() {
        val formatted = MoneyFormatter(AppLanguage.RUSSIAN).format(Money(100_000_05, Currency.UYU))

        assertEquals("100 000", formatted.whole)
        assertEquals(",05", formatted.fraction)
    }

    @Test
    fun `zero is written with two decimals`() {
        assertEquals("$ 0,00", MoneyFormatter(AppLanguage.SPANISH_UY).format(Money.zero(Currency.UYU)).full)
    }
}

class AmountInputTest {
    private fun type(vararg keys: KeypadKey): AmountInput = keys.fold(AmountInput()) { input, key -> input.press(key) }

    @Test
    fun `digits are pushed in from the right as minor units`() {
        val input = type(KeypadKey.Digit(1), KeypadKey.Digit(2), KeypadKey.Digit(5), KeypadKey.Digit(0))

        assertEquals(1_250L, input.minor)
        assertEquals(Money(1_250, Currency.USD), input.toMoney(Currency.USD))
    }

    @Test
    fun `double zero multiplies by one hundred`() {
        assertEquals(700L, type(KeypadKey.Digit(7), KeypadKey.DoubleZero).minor)
    }

    @Test
    fun `leading zeros are ignored`() {
        assertEquals(0L, type(KeypadKey.Digit(0), KeypadKey.DoubleZero).minor)
        assertEquals(3L, type(KeypadKey.Digit(0), KeypadKey.Digit(3)).minor)
    }

    @Test
    fun `backspace removes the last digit and clear resets`() {
        val input = type(KeypadKey.Digit(4), KeypadKey.Digit(2))

        assertEquals(4L, input.press(KeypadKey.Backspace).minor)
        assertEquals(0L, input.press(KeypadKey.Clear).minor)
        assertEquals(0L, AmountInput().press(KeypadKey.Backspace).minor)
    }

    @Test
    fun `input stops at the maximum number of digits`() {
        val full = AmountInput(minor = 99_999, maxDigits = 5)

        assertEquals(99_999L, full.press(KeypadKey.Digit(1)).minor)
        assertEquals(99_999L, full.press(KeypadKey.DoubleZero).minor)
        assertEquals(9_999L, AmountInput(minor = 9_999, maxDigits = 5).press(KeypadKey.DoubleZero).minor)
    }

    @Test(expected = IllegalArgumentException::class)
    fun `keypad digits are single digits`() {
        KeypadKey.Digit(10)
    }

    @Test(expected = IllegalArgumentException::class)
    fun `amount input cannot be negative`() {
        AmountInput(minor = -5)
    }
}

class TerminalSettingsTest {
    @Test
    fun `defaults are Spanish, pesos, sound on, front camera, no diagnostic frame`() {
        val settings = TerminalSettings()

        assertEquals(AppLanguage.SPANISH_UY, settings.language)
        assertEquals(Currency.UYU, settings.currency)
        assertTrue(settings.soundEnabled)
        assertEquals(CameraLens.FRONT, settings.cameraLens)
        assertFalse(settings.showFaceFrame)
    }

    @Test
    fun `only the front camera mirrors its preview`() {
        assertTrue(CameraLens.FRONT.mirrorsPreview)
        assertFalse(CameraLens.BACK.mirrorsPreview)
        assertEquals(CameraLens.BACK, CameraLens.fromName("BACK"))
        assertEquals(CameraLens.FRONT, CameraLens.fromName("SIDE"))
    }
}
