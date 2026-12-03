package com.pos.newUI.operations

import android.util.Log
import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateDp
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Divider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.pos.R
import com.pos.common
import com.pos.core.payment.Operation
import com.pos.core.payment.OperationType
import com.pos.core.trimTrailingZero
import com.pos.newUI.AppState
import com.pos.newUI.PosAppTheme
import com.pos.newUI.getFirstAllowed
import com.pos.newUI.terminal.SaleScreen
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.launch
import java.time.format.DateTimeFormatter


@Composable
fun TransHistoryScreen() {
    val coroutineScope = rememberCoroutineScope()
    var operations by remember { mutableStateOf<List<Operation>>(emptyList()) }
    var isLoading by remember { mutableStateOf(true) }
    var searchQuery by remember { mutableStateOf("") }
    var expandedOperation by remember { mutableStateOf<Long?>(null) }

    BackHandler {
        common?.core?.let { getFirstAllowed(it.getConfig()) }?.let { AppState.setActiveScreen(it) }
    }

    LaunchedEffect(Unit) {
        coroutineScope.launch {
            try {
                operations = common!!.core.getOperations()
                isLoading = false
            } catch (e: Exception) {
                isLoading = false
                e.printStackTrace()
                AppState.showError(e.localizedMessage)
            }
        }
    }

    AppState.setAppTitle("Transaction History")

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp)
    ) {
        SearchBar(
            searchQuery = searchQuery,
            onSearchQueryChanged = { searchQuery = it }
        )

        Spacer(modifier = Modifier.height(16.dp))

        if (isLoading) {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
        } else {
            val filteredOperations = operations.filter {
                it.RRN?.contains(searchQuery, ignoreCase = true) ?: true
            }

            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                //verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                items(filteredOperations) { operation ->
                    TransactionCard(
                        operation = operation,
                        isExpanded = expandedOperation == operation.id,
                        onCardClick = {
                            expandedOperation = if (expandedOperation == operation.id) null else operation.id
                        }
                    )
                }
            }
        }
    }
}

@Composable
fun SearchBar(searchQuery: String, onSearchQueryChanged: (String) -> Unit) {
    var isExpanded by remember { mutableStateOf(false) }
    val focusRequester = remember { FocusRequester() }
    val keyboardController = LocalSoftwareKeyboardController.current

    Card(
        modifier = Modifier
            .fillMaxWidth()
            .padding(bottom = 8.dp)
            .clickable {
                isExpanded = true
            },
        shape = RoundedCornerShape(12.dp),
        elevation = CardDefaults.cardElevation(8.dp)
    ) {
        if (isExpanded) {
            OutlinedTextField(
                value = searchQuery,
                onValueChange = {
                    if (it.all { char -> char.isDigit() }) {
                        onSearchQueryChanged(it)
                    }
                },
                placeholder = { Text("Enter RRN") },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(8.dp)
                    .focusRequester(focusRequester),
                keyboardOptions = KeyboardOptions(
                    keyboardType = KeyboardType.Number,
                    imeAction = ImeAction.Done
                ),
                singleLine = true,
                leadingIcon = {
                    Icon(imageVector = Icons.Default.Search, contentDescription = "Search Icon")
                },
                trailingIcon = {
                    IconButton(onClick = {
                        isExpanded = false
                        keyboardController?.hide()
                    }) {
                        Icon(
                            imageVector = Icons.Default.Check,
                            contentDescription = "Close Search"
                        )
                    }
                }
            )


            LaunchedEffect(Unit) {
                focusRequester.requestFocus()
                keyboardController?.show()
            }
        } else {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(16.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Icon(
                    imageVector = Icons.Default.Search,
                    contentDescription = "Search Icon",
                    modifier = Modifier.size(24.dp)
                )
                Spacer(modifier = Modifier.width(8.dp))
                Text(
                    text = "Search",
                    style = MaterialTheme.typography.bodyLarge
                )
            }
        }
    }
}


@Composable
fun TransactionCard(
    operation: Operation,
    isExpanded: Boolean,
    onCardClick: () -> Unit
) {
    val formatter = DateTimeFormatter.ofPattern("dd.MM.yyyy")
    val formattedDate = operation.transDateTime.format(formatter)

    val operationType = when (operation.operation) {
        OperationType.PURCHASE.ordinal -> "Purchase"
        OperationType.REFUND.ordinal -> "Refund"
        OperationType.INSTALLMENT.ordinal -> "Installment"
        OperationType.REPAYMENT.ordinal -> "Repayment"
        else -> "Unknown"
    }

    Box(
        modifier = Modifier
            .padding(8.dp)
            .fillMaxWidth()
    ) {
        Card(
            shape = RoundedCornerShape(12.dp),
            elevation = CardDefaults.cardElevation(12.dp),
            colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
            modifier = Modifier
                .clickable(onClick = onCardClick)
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                // Верхняя строка
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(
                            painter = painterResource(
                                id = if (operation.isSuccess) R.drawable.check else R.drawable.error
                            ),
                            contentDescription = "Status Icon",
                            tint = if (operation.isSuccess) Color(0xFF0AD969) else Color.Red,
                            modifier = Modifier.size(24.dp)
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Column {
                            Text(
                                text = operationType + if (operation.isCancel) " (Cancel)" else "",
                                style = MaterialTheme.typography.bodyLarge
                            )
                            Text(
                                text = formattedDate,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.6f)
                            )
                        }
                    }
                    Column(horizontalAlignment = Alignment.End) {
                        Text(
                            text = "*${operation.card.takeLast(4)}",
                            style = MaterialTheme.typography.titleLarge
                        )
                        Text(
                            text = "${"%f".format(operation.amount.toDouble() / operation.currencyExponent ).trimTrailingZero()} ${operation.currency}",
                            style = MaterialTheme.typography.bodyLarge
                        )
                    }
                }

                if (isExpanded) {
                    Divider(color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.2f))

                    Column(
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        DetailRow("Transaction Type", operationType)
                        DetailRow("Amount", "${"%f".format(operation.amount.toDouble() / operation.currencyExponent ).trimTrailingZero()} ${operation.currency}")
                        DetailRow("Card", "${operation.card.take(6)}******${operation.card.takeLast(4)}")
                        DetailRow("Date", formattedDate)
                        DetailRow("Authorization Code", operation.authCode ?: "N/A")
                        DetailRow("RRN", operation.RRN ?: "N/A")
                        DetailRow("Response Code", operation.respCode ?: "N/A")
                    }

                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Button(
                            onClick = {
                                GlobalScope.launch {
                                    try {
                                        common!!.core.printReciept(operation.id)
                                    } catch (e: Exception) {
                                        AppState.showError(e.localizedMessage)
                                    }
                                }
                            },
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(40.dp),
                            shape = RoundedCornerShape(12.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = Color(0xFF007AFF),
                                contentColor = Color.White
                            ),
                            elevation = ButtonDefaults.buttonElevation(8.dp)
                        ) {
                            Text("Print Receipt", fontSize = 18.sp)
                        }
//TODO:
//                        if (operation.isSuccess && !operation.isCancel) {
//                            Button(
//                                onClick = { /* Логика возврата */ },
//                                modifier = Modifier
//                                    .fillMaxWidth()
//                                    .height(40.dp),
//                                shape = RoundedCornerShape(12.dp),
//                                colors = ButtonDefaults.buttonColors(
//                                    containerColor = Color(0xFF007AFF),
//                                    contentColor = Color.White
//                                ),
//                                elevation = ButtonDefaults.buttonElevation(8.dp)
//                            ) {
//                                Text("Refund", fontSize = 18.sp)
//                            }
//
//                            Button(
//                                onClick = { /* Логика отмены */ },
//                                modifier = Modifier
//                                    .fillMaxWidth()
//                                    .height(40.dp),
//                                shape = RoundedCornerShape(12.dp),
//                                colors = ButtonDefaults.buttonColors(
//                                    containerColor = Color(0xFF007AFF),
//                                    contentColor = Color.White
//                                ),
//                                elevation = ButtonDefaults.buttonElevation(8.dp)
//                            ) {
//                                Text("Cancel", fontSize = 18.sp)
//                            }
//                        }
                    }
                }
            }
        }
    }
}


@Composable
fun DetailRow(label: String, value: String) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.7f)
        )
        Text(
            text = value,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.Bold
        )
    }
}


@Preview(showBackground = true)
@Composable
fun PreviewTerminalScreen() {
    PosAppTheme {
        TransHistoryScreen()
    }
}