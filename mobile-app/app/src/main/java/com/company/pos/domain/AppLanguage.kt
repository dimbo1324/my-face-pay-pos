package com.company.pos.domain

import java.util.Locale

/**
 * Languages of the terminal UI. Each carries its own number style, so amounts are written
 * the way a customer of that language expects regardless of the device locale.
 */
enum class AppLanguage(
    val tag: String,
    val nativeName: String,
    val groupingSeparator: Char,
    val decimalSeparator: Char,
) {
    SPANISH_UY(tag = "es-UY", nativeName = "Español", groupingSeparator = '.', decimalSeparator = ','),
    ENGLISH(tag = "en", nativeName = "English", groupingSeparator = ',', decimalSeparator = '.'),
    RUSSIAN(tag = "ru", nativeName = "Русский", groupingSeparator = ' ', decimalSeparator = ','),
    ;

    val locale: Locale
        get() = Locale.forLanguageTag(tag)

    val shortCode: String
        get() = tag.substringBefore('-').uppercase(Locale.ROOT)

    companion object {
        val DEFAULT: AppLanguage = SPANISH_UY

        fun fromTag(tag: String?): AppLanguage = entries.firstOrNull { it.tag == tag } ?: DEFAULT
    }
}
