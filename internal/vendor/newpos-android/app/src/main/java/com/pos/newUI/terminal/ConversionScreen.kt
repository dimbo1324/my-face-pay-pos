import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.pos.common
import com.pos.core.config.Currency
import com.pos.log
import com.pos.newUI.AppState
import com.pos.newUI.PosAppTheme
import com.pos.newUI.Screen
import com.pos.newUI.pay
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ConversionScreen() {
    val coroutineScope = rememberCoroutineScope()

    BackHandler {
        AppState.setActiveScreen(Screen.SaleConversion)
    }

    var selectedCurrency by remember { mutableStateOf<Currency?>(null) }
    var exchangeRate by remember { mutableStateOf("0.0") }
    var finalAmount by remember { mutableStateOf<Long?>(null) }
    var currencyList by remember { mutableStateOf<List<Currency>>(emptyList()) }
    var isRequestingRate by remember { mutableStateOf(false) }

    val currentAmount = AppState.amount.value
    val currentCurrency = AppState.currency.value
    val currentCurrencyExponent by remember(currentCurrency) {
        mutableStateOf(
            common!!.core.getConfig().currencies
                ?.find { it.currencyName == currentCurrency }
                ?.transCurrencyExponent ?: 1
        )
    }

    LaunchedEffect(Unit) {
        val config = common!!.core.getConfig()
        val currencyCodes = config.general?.currency_request_rate_list?.split(",")?.map { it.toInt() } ?: emptyList()
        val currencies = config.currencies?.filter { currency -> currency.currencyCode in currencyCodes } ?: emptyList()

        currencyList = currencies
        selectedCurrency = currencies.firstOrNull()
    }

    AppState.setAppTitle("Currency Conversion")

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp)
    ) {
        // Основная карточка для текущей суммы и выбора валюты
        Card(
            modifier = Modifier
                .fillMaxWidth()
                .height(250.dp),
            shape = RoundedCornerShape(12.dp),
            elevation = CardDefaults.cardElevation(8.dp)
        ) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                horizontalAlignment = Alignment.Start
            ) {
                // Текущая сумма и валюта
                Text(
                    text = "Current Amount:",
                    style = MaterialTheme.typography.bodyMedium.copy(color = Color.Gray)
                )
                Text(
                    text = "$currentAmount $currentCurrency",
                    style = MaterialTheme.typography.bodyLarge.copy(fontSize = 18.sp, fontWeight = FontWeight.Bold)
                )

                // Заголовок и выбор валюты
                Text(
                    text = "Convert to:",
                    style = MaterialTheme.typography.bodyMedium.copy(fontSize = 16.sp, color = Color.Gray)
                )

                // Используем ExposedDropdownMenuBox для списка валют
                var isDropdownExpanded by remember { mutableStateOf(false) }
                ExposedDropdownMenuBox(
                    expanded = isDropdownExpanded,
                    onExpandedChange = { isDropdownExpanded = !isDropdownExpanded }
                ) {
                    OutlinedTextField(
                        value = selectedCurrency?.currencyName ?: "Select Currency",
                        onValueChange = {},
                        readOnly = true,
                        trailingIcon = {
                            ExposedDropdownMenuDefaults.TrailingIcon(expanded = isDropdownExpanded)
                        },
                        modifier = Modifier
                            .fillMaxWidth()
                            .menuAnchor(MenuAnchorType.PrimaryNotEditable, enabled = true),
                        singleLine = true
                    )
                    ExposedDropdownMenu(
                        expanded = isDropdownExpanded,
                        onDismissRequest = { isDropdownExpanded = false },
                        modifier = Modifier.wrapContentWidth()
                    ) {
                        currencyList.forEach { currency ->
                            DropdownMenuItem(
                                text = { Text(currency.currencyName ?: "Unknown Currency") },
                                onClick = {
                                    finalAmount = -1L
                                    selectedCurrency = currency
                                    isDropdownExpanded = false
                                }
                            )
                        }
                    }
                }

                Spacer(modifier = Modifier.weight(1f))

                // Кнопка "Get Exchange Rate"
                Button(
                    onClick = {
                        coroutineScope.launch(Dispatchers.Main) {
                            isRequestingRate = true
                            try {
                                val (convertedAmount, rate) = common!!.core.getFinalAmount(
                                    (currentAmount.toDouble() * currentCurrencyExponent).toLong(),
                                    currentCurrency,
                                    selectedCurrency?.currencyName ?: ""
                                )
                                finalAmount = convertedAmount
                                exchangeRate = rate

                                if (convertedAmount.toInt() == -1) {
                                    common!!.showInfoScreen("Unable to get exchange rate.", true)
                                    finalAmount = -1
                                }

                            } catch (e: Exception) {
                                common!!.showInfoScreen("Unable to get exchange rate.", true)
                                finalAmount = -1
                            } finally {
                                isRequestingRate = false
                            }
                        }
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(48.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF007AFF)),
                    shape = RoundedCornerShape(12.dp),
                    elevation = ButtonDefaults.buttonElevation(8.dp),
                    enabled = !isRequestingRate
                ) {
                    if (isRequestingRate) {
                        CircularProgressIndicator(color = Color.White, modifier = Modifier.size(24.dp))
                    } else {
                        Text("Get Exchange Rate", color = Color.White, fontSize = 16.sp)
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(16.dp))

        // Карточка для отображения результата
        Card(
            modifier = Modifier
                .fillMaxWidth()
                .height(100.dp),
            shape = RoundedCornerShape(12.dp),
            elevation = CardDefaults.cardElevation(8.dp)
        ) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.Center,
                horizontalAlignment = Alignment.Start
            ) {
                if (finalAmount != null && finalAmount != -1L) {
                    val decimalPlaces = selectedCurrency?.transCurrencyExponent.toString().length - 1
                    val formattedFinalAmount = String.format(
                        "%.${decimalPlaces}f",
                        finalAmount?.toDouble()?.div(selectedCurrency?.transCurrencyExponent ?: 1)
                    ).trimEnd('0').trimEnd('.')

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Text(
                            text = "Converted Amount:",
                            style = MaterialTheme.typography.bodyLarge.copy(color = Color.Gray)
                        )
                        Text(
                            text = "$formattedFinalAmount ${selectedCurrency?.currencyName}",
                            style = MaterialTheme.typography.bodyLarge.copy(fontSize = 18.sp, fontWeight = FontWeight.Bold)
                        )
                    }

                    Spacer(modifier = Modifier.height(8.dp))

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Text(
                            text = "Exchange Rate:",
                            style = MaterialTheme.typography.bodyMedium.copy(color = Color.Gray)
                        )
                        Text(
                            text = exchangeRate,
                            style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Bold)
                        )
                    }
                } else {
                    Text(
                        text = "Please select a currency and get the exchange rate",
                        style = MaterialTheme.typography.bodySmall.copy(color = Color.Gray),
                        textAlign = TextAlign.Center
                    )
                }
            }
        }

        Spacer(modifier = Modifier.weight(1f))

        // Кнопки действий
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            // Кнопка "Original Currency"
            Button(
                onClick = {
                    pay(currentAmount, currentCurrency)
                },
                modifier = Modifier
                    .weight(1f)
                    .height(48.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF007AFF)),
                shape = RoundedCornerShape(12.dp),
                elevation = ButtonDefaults.buttonElevation(8.dp)
            ) {
                Text("Pay Original", color = Color.White, fontSize = 14.sp)
            }

            // Кнопка "Converted Currency"
            Button(
                onClick = {
                    val decimalPlaces = selectedCurrency?.transCurrencyExponent.toString().length - 1
                    val formattedFinalAmount = String.format(
                        "%.${decimalPlaces}f",
                        finalAmount?.toDouble()?.div(selectedCurrency?.transCurrencyExponent ?: 1)
                    ).trimEnd('0').trimEnd('.')

                    pay(formattedFinalAmount, selectedCurrency!!.currencyName!!)

                },
                modifier = Modifier
                    .weight(1f)
                    .height(48.dp),
                enabled = finalAmount != null && finalAmount != -1L,
                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF007AFF)),
                shape = RoundedCornerShape(12.dp),
                elevation = ButtonDefaults.buttonElevation(8.dp)
            ) {
                Text("Pay Converted", color = Color.White, fontSize = 14.sp)
            }
        }
    }
}
@Preview(showBackground = true)
@Composable
fun PreviewConversionScreen() {
    PosAppTheme {
        ConversionScreen()
    }
}