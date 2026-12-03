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
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.pos.common
import com.pos.core.config.Config
import com.pos.core.config.Capk
import com.pos.newUI.AppState
import com.pos.newUI.Screen

@Composable
fun EditCAPKScreen() {
    var config by remember { mutableStateOf<Config?>(null) }
    var capks by remember { mutableStateOf<List<Capk>>(emptyList()) }
    var isLoading by remember { mutableStateOf(true) }

    BackHandler {
        AppState.setActiveScreen(Screen.EditConfig)
    }

    // Загрузка конфигурации
    LaunchedEffect(Unit) {
        isLoading = true
        try {
            config = common!!.core.getConfig()
            capks = config?.capks ?: emptyList()
        } catch (e: Exception) {
            e.printStackTrace()
            AppState.showError(e.localizedMessage)
        } finally {
            isLoading = false
        }
    }

    AppState.setAppTitle("Edit CAPKs")

    Box(
        modifier = Modifier.fillMaxSize()
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(bottom = 76.dp) // Отступ для кнопки сохранения
        ) {
            if (isLoading) {
                Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator()
                }
            } else {
                LazyColumn(
                    modifier = Modifier.weight(1f).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp)
                ) {
                    // Список карточек CAPK
                    items(capks.size) { index ->
                        CapkCard(
                            capk = capks[index],
                            onRemove = {
                                capks = capks.toMutableList().apply { removeAt(index) }
                            },
                            onUpdate = { updatedCapk ->
                                capks = capks.toMutableList().apply { this[index] = updatedCapk }
                            }
                        )
                    }

                    // Кнопка добавления новой CAPK
                    item {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.Center
                        ) {
                            IconButton(
                                onClick = {
                                    capks = capks + Capk(
                                        RID = "New RID",
                                        publicKeyIndex = "0",
                                        publicKeyModule = "Default Module"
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
                                    contentDescription = "Add New CAPK",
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
                val updatedConfig = config?.copy(capks = capks)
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
            Text("Save CAPKs", style = MaterialTheme.typography.labelLarge)
        }
    }
}

@Composable
fun CapkCard(
    capk: Capk,
    onRemove: () -> Unit,
    onUpdate: (Capk) -> Unit,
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
                    text = capk.RID ?: "Unknown RID",
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.weight(1f)
                )

                // Кнопка удаления
                IconButton(onClick = onRemove) {
                    Icon(Icons.Default.Close, contentDescription = "Remove CAPK")
                }
            }

            if (expanded) {
                Spacer(modifier = Modifier.height(8.dp))
                CapkField("RID", capk.RID ?: "") {
                    onUpdate(capk.copy(RID = it))
                }
                CapkField("Public Key Index", capk.publicKeyIndex ?: "") {
                    onUpdate(capk.copy(publicKeyIndex = it))
                }
                CapkField("Public Key Module", capk.publicKeyModule ?: "") {
                    onUpdate(capk.copy(publicKeyModule = it))
                }
                CapkField("Public Key Check Value", capk.publicKeyCheckValue ?: "") {
                    onUpdate(capk.copy(publicKeyCheckValue = it))
                }
                CapkField("Public Key Exponent", capk.publicKeyExponent ?: "") {
                    onUpdate(capk.copy(publicKeyExponent = it))
                }
                CapkField("Public Key Expiry Date", capk.publicKeyExpiryDate ?: "") {
                    onUpdate(capk.copy(publicKeyExpiryDate = it))
                }
                CapkField("Public Key Hash Algorithm", capk.publicKeyHashAlg ?: "") {
                    onUpdate(capk.copy(publicKeyHashAlg = it))
                }
                CapkField("Public Key Algorithm", capk.publicKeyAlg ?: "") {
                    onUpdate(capk.copy(publicKeyAlg = it))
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
fun CapkField(label: String, value: String, keyboardType: KeyboardType = KeyboardType.Text, onValueChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        modifier = Modifier.fillMaxWidth(),
        keyboardOptions = KeyboardOptions.Default.copy(keyboardType = keyboardType),
        singleLine = true
    )
}