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
import androidx.compose.ui.unit.sp
import com.pos.R
import com.pos.common
import com.pos.core.PayStatus
import com.pos.newUI.AppState
import com.pos.newUI.NumPad
import com.pos.newUI.PosAppTheme
import com.pos.newUI.Screen
import com.pos.newUI.getFirstAllowed
import com.pos.newUI.pay
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.launch

@Composable
fun SaleScreen(modifier: Modifier = Modifier) {
    AppState.setAppTitle(stringResource(id = R.string.terminal_title))
    BackHandler {
        common?.core?.let { getFirstAllowed(it.getConfig()) }?.let { AppState.setActiveScreen(it) }
    }
    var amount by remember { mutableStateOf("0") }
    var selectedCurrency by remember { mutableStateOf("USD") }
    val currencies = remember {
        try {
            val currencies = getCurrencies()
            selectedCurrency = currencies[0]
            currencies
        } catch (e: Exception) {
            AppState.showError(e.localizedMessage)
            emptyList()
        }
    }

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
                    text = stringResource(R.string.label_amount),
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.padding(bottom = 8.dp)
                )

                // Строка с суммой и выбором валюты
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
                    // Поле для суммы
                    Box(
                        modifier = Modifier
                            .weight(2f)
                            .padding(start = 16.dp),
                        contentAlignment = Alignment.CenterStart
                    ) {
                        val fontSize = when {
                            amount.length <= 6 -> 36.sp
                            amount.length <= 9 -> 30.sp
                            amount.length <= 12 -> 24.sp
                            amount.length <= 15 -> 18.sp
                            amount.length <= 18 -> 12.sp
                            else -> 6.sp
                        }

                        Text(
                            text = amount,
                            style = MaterialTheme.typography.displaySmall.copy(fontSize = fontSize),
                            maxLines = 1
                        )
                    }

                    // Выбор валюты
                    Box(
                        modifier = Modifier
                            .weight(0.9f)
                            .background(MaterialTheme.colorScheme.surface)
                            .border(
                                2.dp,
                                MaterialTheme.colorScheme.onSurface,
                                RoundedCornerShape(16.dp)
                            )
                            .clickable {  }
                            .padding(9.dp),
                        contentAlignment = Alignment.Center
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(
                                painter = painterResource(id = R.drawable.arrow_right),
                                contentDescription = "Dropdown Arrow",
                                modifier = Modifier.size(20.dp)
                            )
                            CurrencyDropdown(
                                selectedCurrency = selectedCurrency,
                                currencies = currencies,
                                onCurrencySelected = { selectedCurrency = it }
                            )
                        }
                    }
                    Spacer(modifier = Modifier.width(16.dp))
                }

                Spacer(modifier = Modifier.height(16.dp))

                // Цифровая клавиатура
                NumPad(
                    onNumberClick = { num ->
                        if (amount == "0") {
                            amount = num
                        } else if (amount.length < 15) {
                            amount += num
                        }
                    },
                    onDelete = {
                        if (amount.length > 1) {
                            amount = amount.dropLast(1)
                        } else {
                            amount = "0"
                        }
                    },
                    onDotClick = {
                        if (!amount.contains(".")) {
                            amount += "."
                        }
                    }
                )
            }
        }

        Spacer(modifier = Modifier.height(16.dp))

        // Кнопка оплаты
        Button(
            onClick = { pay(amount,selectedCurrency) },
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
            Text(stringResource(R.string.label_sale), style = MaterialTheme.typography.labelLarge)
        }
    }
}

@Composable
fun CurrencyDropdown(
    selectedCurrency: String,
    currencies: List<String>,
    onCurrencySelected: (String) -> Unit
) {
    var expanded by remember { mutableStateOf(false) }

    Box(modifier = Modifier.clickable { expanded = true }) {
        Text(
            text = selectedCurrency,
            style = MaterialTheme.typography.bodyLarge
        )
        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false }
        ) {
            currencies.forEach { currency ->
                DropdownMenuItem(
                    onClick = {
                        onCurrencySelected(currency)
                        expanded = false
                    },
                    text = { Text(text = currency) }
                )
            }
        }
    }
}


fun getCurrencies(): List<String> {
    return try {
        val currencies = common?.core?.getCurrencyList()
            ?.mapNotNull { it.currencyName }
            ?: throw Exception("Failed to load currencies: null result")

        if (currencies.isEmpty()) throw Exception("Currency list is empty")
        currencies
    } catch (e: Exception) {
        e.printStackTrace()
        throw e
    }
}




@Preview(showBackground = true)
@Composable
fun PreviewTerminalScreen() {
    PosAppTheme {
        SaleScreen()
    }
}