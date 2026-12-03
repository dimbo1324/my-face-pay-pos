package com.pos.newUI


import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.pos.R
import com.pos.newUI.PosAppTheme


@Composable
fun NumPad(
    onNumberClick: (String) -> Unit,
    onDelete: () -> Unit,
    onDotClick: () -> Unit
) {
    val rows = listOf(
        listOf("1", "2", "3"),
        listOf("4", "5", "6"),
        listOf("7", "8", "9"),
        listOf(".", "0", "←")
    )

    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        rows.forEach { row ->
            Row(
                horizontalArrangement = Arrangement.Center,
                modifier = Modifier.fillMaxWidth()
            ) {
                row.forEach { key ->
                    Button(
                        onClick = {
                            when (key) {
                                "." -> onDotClick()
                                "←" -> onDelete()
                                else -> onNumberClick(key)
                            }
                        },
                        modifier = Modifier
                            .padding(4.dp)
                            .weight(1f)
                            .height(50.dp) // Размер кнопок
                            .background(MaterialTheme.colorScheme.surface),
                        shape = RoundedCornerShape(12.dp), // Скругление кнопок
                        colors = ButtonDefaults.buttonColors(
                            containerColor = MaterialTheme.colorScheme.background, // Цвет фона кнопки
                            contentColor = MaterialTheme.colorScheme.secondary// Цвет текста кнопки
                        ),
                        elevation = ButtonDefaults.buttonElevation(8.dp) // Добавляем тень
                    ) {
                        Text(
                            text = key,
                            style = MaterialTheme.typography.titleMedium, // Более крупный текст
                        )
                    }
                }
            }
        }
    }
}

@Preview(showBackground = true)
@Composable
fun PreviewNumPad() {
    PosAppTheme {
        NumPad(onNumberClick = {}, onDelete = {}, onDotClick = {})
    }
}