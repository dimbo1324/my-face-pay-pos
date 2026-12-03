import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.pos.common
import com.pos.newUI.AppState
import com.pos.newUI.PosAppTheme
import com.pos.newUI.Screen
import com.pos.newUI.getFirstAllowed

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RepaymentDataScreen() {
    var passportNumber by remember { mutableStateOf("") }
    var paymentNumber by remember { mutableStateOf("") }
    var accountNumber by remember { mutableStateOf("") }
    val isButtonEnabled by remember {
        derivedStateOf {
                    paymentNumber.length in 1..2 &&
                    accountNumber.length in 4..20
        }
    }

    BackHandler {
        common?.core?.let { getFirstAllowed(it.getConfig()) }?.let { AppState.setActiveScreen(it) }
    }

    AppState.setAppTitle("Repayment")

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp),
        verticalArrangement = Arrangement.Top,
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Card(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(12.dp),
            elevation = CardDefaults.cardElevation(8.dp)
        ) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                Text(
                    text = "Repayment Data",
                    style = MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold),
                    textAlign = TextAlign.Center
                )

                Text(
                    text = "Enter the required details",
                    style = MaterialTheme.typography.bodyMedium,
                    textAlign = TextAlign.Center
                )

                OutlinedTextField(
                    value = paymentNumber,
                    onValueChange = { if (it.all { char -> char.isDigit() }) paymentNumber = it.take(2) },
                    label = { Text("Payment Number") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    keyboardOptions = KeyboardOptions(
                        keyboardType = KeyboardType.Number,
                        imeAction = ImeAction.Next
                    ),
                )

                OutlinedTextField(
                    value = accountNumber,
                    onValueChange = { if (it.all { char -> char.isDigit() }) accountNumber = it.take(20) },
                    label = { Text("Account Number") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                    keyboardOptions = KeyboardOptions(
                        keyboardType = KeyboardType.Number,
                        imeAction = ImeAction.Done
                    ),
                )

                Spacer(modifier = Modifier.height(16.dp))

                Button(
                    onClick = {
                        AppState.setInstallmentData(passportNumber,paymentNumber,accountNumber)
                        AppState.setActiveScreen(Screen.Repayment)
                    },
                    enabled = isButtonEnabled,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(60.dp),
                    shape = RoundedCornerShape(12.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF007AFF)),
                    elevation = ButtonDefaults.buttonElevation(8.dp)
                ) {
                    Text("Confirm", fontSize = 16.sp)
                }
            }
        }
    }
}

@Preview(showBackground = true)
@Composable
fun PreviewRepaymentDataScreen() {
    PosAppTheme {
        RepaymentDataScreen()
    }
}
