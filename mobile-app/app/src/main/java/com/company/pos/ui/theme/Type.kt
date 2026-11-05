package com.company.pos.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

// Единственное место, где задаётся шрифт.
// Человек позже положит onest_regular.ttf / onest_medium.ttf / onest_semibold.ttf в res/font
// и заменит значение ниже на FontFamily(Font(R.font.onest_regular, FontWeight.Normal), ...).
val PosFontFamily: FontFamily = FontFamily.SansSerif

@Immutable
data class PosTypography(
    val amount: TextStyle =
        TextStyle(
            fontFamily = PosFontFamily,
            fontWeight = FontWeight.SemiBold,
            fontSize = 56.sp,
            lineHeight = 60.sp,
            letterSpacing = (-0.5).sp,
            fontFeatureSettings = "tnum",
        ),
    val title: TextStyle =
        TextStyle(
            fontFamily = PosFontFamily,
            fontWeight = FontWeight.SemiBold,
            fontSize = 22.sp,
            lineHeight = 28.sp,
        ),
    val body: TextStyle =
        TextStyle(
            fontFamily = PosFontFamily,
            fontWeight = FontWeight.Normal,
            fontSize = 16.sp,
            lineHeight = 22.sp,
        ),
    val label: TextStyle =
        TextStyle(
            fontFamily = PosFontFamily,
            fontWeight = FontWeight.Medium,
            fontSize = 12.sp,
            lineHeight = 16.sp,
            letterSpacing = 1.2.sp,
        ),
)
