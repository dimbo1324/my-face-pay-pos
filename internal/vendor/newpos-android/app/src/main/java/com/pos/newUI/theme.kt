package com.pos.newUI

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp


@Composable
fun PosAppTheme(content: @Composable () -> Unit) {

    // **Цветовая схема**
    val colorScheme = lightColorScheme(
        primary = Color(0xFF000000),   // Основной цвет (фиолетовый)
        onPrimary = Color.White,       // Текст на кнопке
        background = Color(0xFFF5F5F5), // Фон приложения
        surface = Color.White,         // Поверхности (карточки)
        error = Color(0xFFB00020),     // Ошибки
        onError = Color.White
    )

    // **Типографика**
    val typography = Typography(
        bodyLarge = TextStyle(fontSize = 18.sp),  // Обычный текст
        labelLarge = TextStyle(fontSize = 16.sp), // Текст на кнопках
        titleLarge = TextStyle(fontSize = 24.sp)  // Заголовки
    )

    // **Формы (углы кнопок и карточек)**
    val shapes = Shapes(
        small = RoundedCornerShape(4.dp),  // Маленькие элементы
        medium = RoundedCornerShape(8.dp), // Средние элементы (кнопки)
        large = RoundedCornerShape(16.dp)  // Карточки
    )

    // Применяем тему
    MaterialTheme(
        colorScheme = colorScheme,
        typography = typography,
        shapes = shapes,
        content = content
    )
}