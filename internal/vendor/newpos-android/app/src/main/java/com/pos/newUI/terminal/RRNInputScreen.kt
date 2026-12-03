package com.pos.newUI.terminal

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.pos.R
import com.pos.common
import com.pos.core.PayStatus
import com.pos.newUI.AppState
import com.pos.newUI.NumPad
import com.pos.newUI.PosAppTheme
import com.pos.newUI.Screen
import com.pos.newUI.refund
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.launch

@Composable
fun RRNInputScreen(modifier: Modifier = Modifier) {
    AppState.setAppTitle(stringResource(id = R.string.terminal_title))
    BackHandler {
        AppState.setActiveScreen(Screen.Refund)
    }
    var rrn by remember { mutableStateOf("") }

    Column(
        modifier = modifier
            .fillMaxSize()
            .padding(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        // Карточка с полем ввода и валютой
        Card(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(16.dp),
            elevation = CardDefaults.cardElevation(12.dp)
        ) {
            Column(
                modifier = Modifier
                    .background(MaterialTheme.colorScheme.surface)
                    .padding(16.dp),
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                Text(
                    text = stringResource(R.string.label_rrn),
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.padding(bottom = 8.dp)
                )

                // Строка с rrn
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(60.dp)
                        .border(
                            3.dp,
                            MaterialTheme.colorScheme.onSurface,
                            RoundedCornerShape(16.dp)
                        ),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    // Поле для rrn
                    Box(
                        modifier = Modifier
                            .weight(2f)
                            .padding(start = 16.dp),
                        contentAlignment = Alignment.CenterStart
                    ) {
                        Text(
                            text = rrn,
                            style = MaterialTheme.typography.displaySmall
                        )
                    }
                }

                Spacer(modifier = Modifier.height(16.dp))

                // Цифровая клавиатура
                NumPad(
                    onNumberClick = { num ->
                        if (rrn.length < 12) {
                            rrn += num
                        }
                    },
                    onDelete = {
                        if (rrn.isNotEmpty()) {
                            rrn = rrn.dropLast(1)
                        }
                    },
                    onDotClick = {

                    }
                )
            }
        }

        Spacer(modifier = Modifier.height(16.dp))

        // Кнопка оплаты
        Button(
            onClick = {
                refund(AppState.amount.value,AppState.currency.value,rrn)
            },
            modifier = Modifier
                .fillMaxWidth()
                .height(60.dp),
            shape = RoundedCornerShape(12.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = Color(0xFF007AFF),
                contentColor = Color.White
            ),
            elevation = ButtonDefaults.buttonElevation(8.dp)
        ) {
            Text(stringResource(R.string.label_refund), style = MaterialTheme.typography.labelLarge)
        }
    }
}



@Preview(showBackground = true)
@Composable
fun PreviewRRNScreen() {
    PosAppTheme {
        RRNInputScreen()
    }
}