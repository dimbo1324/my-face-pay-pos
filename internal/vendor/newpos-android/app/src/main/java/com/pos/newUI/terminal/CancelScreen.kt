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
import com.pos.newUI.Screen
import com.pos.newUI.cancelInstallment
import com.pos.newUI.cancelPay
import com.pos.newUI.cancelRefund
import com.pos.newUI.getFirstAllowed
import com.pos.newUI.terminal.SaleScreen
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.launch
import java.time.format.DateTimeFormatter

@Composable
fun CancelScreen() {
    val coroutineScope = rememberCoroutineScope()
    var operations by remember { mutableStateOf<List<Operation>>(emptyList()) }
    var isLoading by remember { mutableStateOf(true) }
    var searchQuery by remember { mutableStateOf("") }

    BackHandler {
        common?.core?.let { getFirstAllowed(it.getConfig()) }?.let { AppState.setActiveScreen(it) }
    }

    LaunchedEffect(Unit) {
        coroutineScope.launch {
            try {
                val allOperations = common!!.core.getOperations().filter { it.isSuccess && it.operation != OperationType.REPAYMENT.ordinal }
                val cancelOperations = allOperations.filter { it.isCancel }


                operations = allOperations.filter { op ->
                    !op.isCancel && cancelOperations.none { cancelOp -> cancelOp.RRN == op.RRN }
                }

                isLoading = false
            } catch (e: Exception) {
                isLoading = false
                e.printStackTrace()
                AppState.showError(e.localizedMessage)
            }
        }
    }

    AppState.setAppTitle("Cancel Transaction")

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp)
    ) {
        Text(
            text = "Please select operation for cancel",
            style = MaterialTheme.typography.bodyLarge.copy(fontSize = 20.sp),
            modifier = Modifier.padding(bottom = 16.dp)
        )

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
                verticalArrangement = Arrangement.spacedBy(4.dp)
            ) {
                items(filteredOperations) { operation ->
                    CancelTransactionCard(operation) {
                        coroutineScope.launch {
                            try {
                                when (operation.operation) {
                                    OperationType.PURCHASE.ordinal -> {
                                        cancelPay(
                                            (operation.amount.toDouble() / operation.currencyExponent).toString(),
                                            operation.currency,
                                            operation.RRN ?: "000000000000",
                                            operation.trace
                                        )
                                    }
                                    OperationType.REFUND.ordinal -> {
                                        cancelRefund(
                                            (operation.amount.toDouble() / operation.currencyExponent).toString(),
                                            operation.currency,
                                            operation.RRN ?: "000000000000",
                                            operation.trace
                                        )
                                    }
                                    OperationType.INSTALLMENT.ordinal -> {
                                        cancelInstallment(
                                            (operation.amount.toDouble() / operation.currencyExponent).toString(),
                                            operation.currency,
                                            operation.RRN ?: "000000000000",
                                            operation.trace
                                        )
                                    }
                                }
                            } catch (e: Exception) {
                                AppState.showError(e.localizedMessage)
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun CancelTransactionCard(operation: Operation, onCancelClick: () -> Unit) {
    val formattedDate = operation.transDateTime.format(DateTimeFormatter.ofPattern("dd.MM.yyyy"))

    Card(
        shape = RoundedCornerShape(8.dp),
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onCancelClick)
            .padding(vertical = 4.dp),
        elevation = CardDefaults.cardElevation(4.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(12.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Column {
                Text(
                    text = when (operation.operation) {
                        OperationType.PURCHASE.ordinal -> "Purchase"
                        OperationType.REFUND.ordinal -> "Refund"
                        OperationType.INSTALLMENT.ordinal -> "Installment"
                        else -> "Unknown"
                    },
                    style = MaterialTheme.typography.bodyLarge
                )
                Text(
                    text = "Date: $formattedDate",
                    style = MaterialTheme.typography.bodySmall
                )
                Text(
                    text = "RRN: ${operation.RRN ?: "N/A"}",
                    style = MaterialTheme.typography.bodySmall.copy(color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.7f))
                )
                Text(
                    text = "Amount: ${operation.amount.toDouble() / operation.currencyExponent} ${operation.currency}",
                    style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.Bold)
                )
            }
        }
    }
}