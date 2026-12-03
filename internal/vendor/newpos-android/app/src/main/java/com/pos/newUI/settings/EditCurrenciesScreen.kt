import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.pos.common
import com.pos.core.config.Config
import com.pos.core.config.Currency
import com.pos.newUI.AppState
import com.pos.newUI.Screen
import com.pos.newUI.settings.SettingsScreen

@Composable
fun EditCurrenciesScreen() {
    var config by remember { mutableStateOf<Config?>(null) }
    var currencies by remember { mutableStateOf<List<Currency>>(emptyList()) }
    var isLoading by remember { mutableStateOf(true) }

    BackHandler {
        AppState.setActiveScreen(Screen.EditConfig)
    }

    // Загрузка конфигурации
    LaunchedEffect(Unit) {
        isLoading = true
        try {
            config = common!!.core.getConfig()
            currencies = config?.currencies ?: emptyList()
        } catch (e: Exception) {
            e.printStackTrace()
            AppState.showError(e.localizedMessage)
        } finally {
            isLoading = false
        }
    }

    AppState.setAppTitle("Edit Currencies")

    Box(
        modifier = Modifier.fillMaxSize()
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(bottom = 76.dp) // Добавляем отступ для кнопки внизу
        ) {
            if (isLoading) {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator()
                }
            } else {
                LazyColumn(
                    modifier = Modifier
                        .weight(1f)
                        .padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp)
                ) {
                    // Список карточек валют
                    items(currencies.size) { index ->
                        CurrencyCard(
                            currency = currencies[index],
                            onRemove = {
                                currencies = currencies.toMutableList().apply { removeAt(index) }
                            },
                            onMoveUp = {
                                if (index > 0) {
                                    currencies = currencies.toMutableList().apply {
                                        val temp = this[index]
                                        this[index] = this[index - 1]
                                        this[index - 1] = temp
                                    }
                                }
                            },
                            onMoveDown = {
                                if (index < currencies.size - 1) {
                                    currencies = currencies.toMutableList().apply {
                                        val temp = this[index]
                                        this[index] = this[index + 1]
                                        this[index + 1] = temp
                                    }
                                }
                            },
                            onUpdate = { updatedCurrency ->
                                currencies = currencies.toMutableList().apply { this[index] = updatedCurrency }
                            }
                        )
                    }

                    // Кнопка добавления новой валюты
                    item {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.Center
                        ) {
                            IconButton(
                                onClick = {
                                    currencies = currencies + Currency(
                                        currencyName = "New Currency",
                                        currencyCode = 0,
                                        transCurrencyExponent = 2
                                    )
                                },
                                modifier = Modifier
                                    .background(
                                        color = MaterialTheme.colorScheme.secondary,
                                        shape = RoundedCornerShape(12.dp)
                                    )
                                    .padding(8.dp)
                            ) {
                                Icon(
                                    imageVector = Icons.Default.Add,
                                    contentDescription = "Add New Currency",
                                    tint = Color.White
                                )
                            }
                        }
                    }
                }
            }
        }

        // Фиксированная кнопка "Save Config" внизу
        Button(
            onClick = {
                val updatedConfig = config?.copy(currencies = currencies)
                updatedConfig?.let { common!!.core.saveConfig(it) }
                AppState.setActiveScreen(Screen.Settings)
            },
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .height(80.dp)
                .padding(16.dp),
            shape = RoundedCornerShape(12.dp),
            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF007AFF), contentColor = Color.White),
            elevation = ButtonDefaults.buttonElevation(8.dp)
        ) {
            Text("Save Currencies", style = MaterialTheme.typography.labelLarge)
        }
    }
}


@Composable
fun CurrencyCard(
    currency: Currency,
    onRemove: () -> Unit,
    onMoveUp: () -> Unit,
    onMoveDown: () -> Unit,
    onUpdate: (Currency) -> Unit,
    modifier: Modifier = Modifier
) {
    var expanded by remember { mutableStateOf(false) }

    Card(
        shape = RoundedCornerShape(12.dp),
        modifier = modifier.fillMaxWidth(),
        elevation = CardDefaults.cardElevation(8.dp)
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = currency.currencyName ?: "Unknown Currency",
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.weight(1f)
                )

                // Кнопки перемещения вверх/вниз и удаления
                Row {
                    IconButton(onClick = onMoveUp) {
                        Icon(Icons.Default.KeyboardArrowUp, contentDescription = "Move Up")
                    }
                    IconButton(onClick = onMoveDown) {
                        Icon(Icons.Default.KeyboardArrowDown, contentDescription = "Move Down")
                    }
                    IconButton(onClick = onRemove) {
                        Icon(Icons.Default.Close, contentDescription = "Remove Currency")
                    }
                }
            }

            if (expanded) {
                Spacer(modifier = Modifier.height(8.dp))
                CurrencyField("Currency Name", currency.currencyName ?: "") {
                    onUpdate(currency.copy(currencyName = it))
                }
                CurrencyField("Currency Code", (currency.currencyCode ?: 0).toString(), KeyboardType.Number) {
                    onUpdate(currency.copy(currencyCode = it.toIntOrNull()))
                }
                CurrencyField("Exponent", (currency.transCurrencyExponent ?: 2).toString(), KeyboardType.Number) {
                    onUpdate(currency.copy(transCurrencyExponent = it.toIntOrNull()))
                }
                CurrencyField("Floor Limit", currency.termFloorLimit ?: "") {
                    onUpdate(currency.copy(termFloorLimit = it))
                }
                CurrencyField("Offline Limit", currency.contactlessOfflineFloorLimit ?: "") {
                    onUpdate(currency.copy(contactlessOfflineFloorLimit = it))
                }
                CurrencyField("Contactless Limit", currency.contactlessTransLimit ?: "") {
                    onUpdate(currency.copy(contactlessTransLimit = it))
                }
                CurrencyField("Execute CVM Limit", currency.executeCVMLimit ?: "") {
                    onUpdate(currency.copy(executeCVMLimit = it))
                }
                CurrencyField("Contactless CVM Limit", currency.contactlessExecuteCVMLimit ?: "") {
                    onUpdate(currency.copy(contactlessExecuteCVMLimit = it))
                }
                CurrencyField("No CVM Limit (MIR)", currency.DF52 ?: "") {
                    onUpdate(currency.copy(DF52 = it))
                }
                CurrencyField("Contactless Limit (Non CD-CVM) (MIR)", currency.DF53 ?: "") {
                    onUpdate(currency.copy(DF53 = it))
                }
                CurrencyField("Contactless Limit (CD-CVM) (MIR)", currency.DF54 ?: "") {
                    onUpdate(currency.copy(DF54 = it))
                }
                CurrencyField("Execute CVM Limit (MIR)", currency.DF78 ?: "") {
                    onUpdate(currency.copy(DF78 = it))
                }
                CurrencyField("Floor Limit (MC)", currency.DF8123 ?: "") {
                    onUpdate(currency.copy(DF8123 = it))
                }
                CurrencyField("Transaction Limit (No On-device CVM) (MC)", currency.DF8124 ?: "") {
                    onUpdate(currency.copy(DF8124 = it))
                }
                CurrencyField("Transaction Limit (On-device CVM) (MC)", currency.DF8125 ?: "") {
                    onUpdate(currency.copy(DF8125 = it))
                }
                CurrencyField("CVM Required Limit (MC)", currency.DF8126 ?: "") {
                    onUpdate(currency.copy(DF8126 = it))
                }
            }

            Spacer(modifier = Modifier.height(8.dp))

            Button(
                onClick = { expanded = !expanded },
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(12.dp),
                colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.secondary)
            ) {
                Text(if (expanded) "Collapse" else "Expand", color = Color.White, fontSize = 16.sp)
            }
        }
    }
}

@Composable
fun CurrencyField(label: String, value: String, keyboardType: KeyboardType = KeyboardType.Text, onValueChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        modifier = Modifier.fillMaxWidth(),
        keyboardOptions = KeyboardOptions.Default.copy(keyboardType = keyboardType),
        singleLine = true
    )
}

