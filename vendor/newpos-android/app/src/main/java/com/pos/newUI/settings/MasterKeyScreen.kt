import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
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
import com.pos.core.toHex
import com.pos.newUI.AppState
import com.pos.newUI.Screen
import java.util.Locale
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

@Composable
fun MasterKeyScreen() {
    var mkComponent by remember { mutableStateOf("") }
    var componentKCV by remember { mutableStateOf("N/A") }
    var combinedKCV by remember { mutableStateOf("N/A") }
    var isSaveEnabled by remember { mutableStateOf(false) }
    var masterKey by remember { mutableStateOf(ByteArray(16) { 0x00.toByte() }) } // Инициализация masterKey

    BackHandler {
        AppState.setActiveScreen(Screen.Settings)
    }

    AppState.setAppTitle("Master Key Management")

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp),
        verticalArrangement = Arrangement.SpaceBetween
    ) {
        // Карточка для ввода Master Key Component
        Card(
            shape = RoundedCornerShape(12.dp),
            elevation = CardDefaults.cardElevation(8.dp),
            modifier = Modifier.fillMaxWidth()
        ) {
            Column(modifier = Modifier.padding(16.dp)) {
                Text("Enter Master Key Component", style = MaterialTheme.typography.titleLarge)
                Spacer(modifier = Modifier.height(16.dp))

                // Поле ввода MK Component
                OutlinedTextField(
                    value = mkComponent,
                    onValueChange = { mkComponent = it },
                    label = { Text("MK Component (32 hex chars)") },
                    modifier = Modifier.fillMaxWidth(),
                    keyboardOptions = KeyboardOptions.Default.copy(keyboardType = KeyboardType.Text),
                    singleLine = true
                )

                Spacer(modifier = Modifier.height(16.dp))

                // Информация о Component KCV и Combined KCV на одном уровне
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.1f))
                        .padding(vertical = 16.dp)
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text(
                            text = "Component KCV:",
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier.width(150.dp)
                        )
                        Text(
                            text = componentKCV,
                            style = MaterialTheme.typography.bodyMedium.copy(fontSize = 18.sp)
                        )
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text(
                            text = "Combined KCV:",
                            style = MaterialTheme.typography.bodyLarge,
                            modifier = Modifier.width(150.dp)
                        )
                        Text(
                            text = combinedKCV,
                            style = MaterialTheme.typography.bodyMedium.copy(fontSize = 18.sp)
                        )
                    }
                }

                Spacer(modifier = Modifier.height(16.dp))

                // Кнопка Enter Component
                Button(
                    onClick = {
                        val result = calculateComponent(mkComponent, masterKey)
                        componentKCV = result.first ?: "N/A"
                        combinedKCV = result.second ?: "N/A"
                        masterKey = result.third ?: masterKey

                        if(combinedKCV != "N/A")
                            isSaveEnabled = true
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(60.dp),
                    shape = RoundedCornerShape(12.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF007AFF)),
                    elevation = ButtonDefaults.buttonElevation(8.dp)
                ) {
                    Text("Enter Component", color = Color.White, fontSize = 18.sp)
                }
            }
        }

        // Кнопка Save Master Key
        Button(
            onClick = {
                try{
                    val MK = masterKey.toHex()
                    common!!.core.saveMasterKey(MK)
                    AppState.setActiveScreen(Screen.Settings)
                }catch (e : Exception){
                    e.printStackTrace()
                    AppState.showError(e.localizedMessage)
                }

            },
            enabled = isSaveEnabled,
            modifier = Modifier
                .fillMaxWidth()
                .height(60.dp),
            shape = RoundedCornerShape(12.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = if (isSaveEnabled) Color(0xFF007AFF) else Color.Gray,
                contentColor = Color.White
            ),
            elevation = ButtonDefaults.buttonElevation(8.dp)
        ) {
            Text("Save Master Key", style = MaterialTheme.typography.labelLarge)
        }
    }
}

private fun calculateComponent(component: String, currentMasterKey: ByteArray): Triple<String?, String?, ByteArray?> {
    if (component.length == 32) {
        try {
            val componentBinary = component.uppercase(Locale.ROOT).chunked(2).map { it.toInt(16).toByte() }.toByteArray()
            val kcvComponent = calcKCV(componentBinary)?.take(6)
            val combinedKey = xor(currentMasterKey, componentBinary)
            val kcvCombined = calcKCV(combinedKey)?.take(6)
            return Triple(kcvComponent, kcvCombined, combinedKey)
        } catch (e: Exception) {
            common!!.showInfoScreen("Invalid Component Format", true)
        }
    } else {
        common!!.showInfoScreen("Component must be 32 hex characters",true)
    }
    return Triple(null, null, null)
}

private fun xor(a: ByteArray, b: ByteArray): ByteArray {
    val result = ByteArray(a.size.coerceAtMost(b.size))
    for (i in result.indices) {
        result[i] = (a[i].toInt() xor b[i].toInt()).toByte()
    }
    return result
}

private fun calcKCV(component: ByteArray): String? {
    val zeroArray = ByteArray(16) { 0x00.toByte() }
    return try {
        val key: SecretKey = SecretKeySpec(component, "DESede")
        val cipher = Cipher.getInstance("DESede/ECB/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key)
        val cipherText = cipher.doFinal(zeroArray)
        cipherText.toHex()
    } catch (e: Exception) {
        AppState.showError("KCV Calculation Error: ${e.localizedMessage}")
        null
    }
}

private fun ByteArray.toHex(): String = joinToString("") { "%02X".format(it) }

@Preview(showBackground = true)
@Composable
fun PreviewMasterKeyScreen() {
    MasterKeyScreen()
}