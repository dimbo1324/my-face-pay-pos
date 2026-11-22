package com.company.pos.domain

/** The base of a theme: the dark night look or the light day look. */
enum class ThemeMode {
    DARK,
    LIGHT,
    ;

    companion object {
        val DEFAULT: ThemeMode = DARK

        fun fromName(name: String?): ThemeMode = entries.firstOrNull { it.name == name } ?: DEFAULT
    }
}

/**
 * The accent of a theme: one of three colours or a mix of two of them. Red is not offered, it
 * is the colour of a refusal. Together with [ThemeMode] they make twelve themes.
 */
enum class AccentPalette {
    BLUE,
    GREEN,
    YELLOW,
    BLUE_GREEN,
    BLUE_YELLOW,
    GREEN_YELLOW,
    ;

    companion object {
        val DEFAULT: AccentPalette = BLUE

        fun fromName(name: String?): AccentPalette = entries.firstOrNull { it.name == name } ?: DEFAULT
    }
}
