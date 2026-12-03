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
import com.pos.core.config.App
import com.pos.core.config.Config
import com.pos.newUI.AppState
import com.pos.newUI.Screen

@Composable
fun EditEMVAppsScreen() {
    var config by remember { mutableStateOf<Config?>(null) }
    var apps by remember { mutableStateOf<List<App>>(emptyList()) }
    var isLoading by remember { mutableStateOf(true) }

    BackHandler {
        AppState.setActiveScreen(Screen.EditConfig)
    }

    // Загрузка конфигурации
    LaunchedEffect(Unit) {
        isLoading = true
        try {
            config = common!!.core.getConfig()
            apps = config?.apps ?: emptyList()
        } catch (e: Exception) {
            e.printStackTrace()
            AppState.showError(e.localizedMessage)
        } finally {
            isLoading = false
        }
    }

    AppState.setAppTitle("Edit EMV Apps")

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
                    // Список карточек приложений EMV
                    items(apps.size) { index ->
                        AppCard(
                            app = apps[index],
                            onRemove = {
                                apps = apps.toMutableList().apply { removeAt(index) }
                            },
                            onUpdate = { updatedApp ->
                                apps = apps.toMutableList().apply { this[index] = updatedApp }
                            }
                        )
                    }

                    // Кнопка добавления нового приложения
                    item {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.Center
                        ) {
                            IconButton(
                                onClick = {
                                    apps = apps + App(
                                        aid = "New AID",
                                        appVerNumber = "1.0",
                                        riskManData = "Default Risk Data"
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
                                    contentDescription = "Add New App",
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
                val updatedConfig = config?.copy(apps = apps)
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
            Text("Save EMV Apps", style = MaterialTheme.typography.labelLarge)
        }
    }
}

@Composable
fun AppCard(
    app: App,
    onRemove: () -> Unit,
    onUpdate: (App) -> Unit,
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
                    text = app.aid ?: "Unknown AID",
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.weight(1f)
                )

                // Кнопка удаления
                IconButton(onClick = onRemove) {
                    Icon(Icons.Default.Close, contentDescription = "Remove App")
                }
            }

            if (expanded) {
                Spacer(modifier = Modifier.height(8.dp))
                AppField("AID", app.aid ?: "") {
                    onUpdate(app.copy(aid = it))
                }
                AppField("App Version Number", app.appVerNumber ?: "") {
                    onUpdate(app.copy(appVerNumber = it))
                }
                AppField("Risk Management Data", app.riskManData ?: "") {
                    onUpdate(app.copy(riskManData = it))
                }
                AppField("App Selection ID", app.appSelID ?: "") {
                    onUpdate(app.copy(appSelID = it))
                }
                AppField("TAC Default", app.TACdefault ?: "") {
                    onUpdate(app.copy(TACdefault = it))
                }
                AppField("TAC Online", app.TAConline ?: "") {
                    onUpdate(app.copy(TAConline = it))
                }
                AppField("TAC Denial", app.TACdenial ?: "") {
                    onUpdate(app.copy(TACdenial = it))
                }
                AppField("DDOL Default", app.DDOLdefault ?: "") {
                    onUpdate(app.copy(DDOLdefault = it))
                }
                AppField("Threshold Value", app.thresholdVal ?: "") {
                    onUpdate(app.copy(thresholdVal = it))
                }
                AppField("Max Target Percent", app.maxTargetPercent ?: "") {
                    onUpdate(app.copy(maxTargetPercent = it))
                }
                AppField("Target Percent", app.targetPercent ?: "") {
                    onUpdate(app.copy(targetPercent = it))
                }
                AppField("TTQ", app.TTQ ?: "") {
                    onUpdate(app.copy(TTQ = it))
                }
                AppField("Contactless TAC Default", app.contactlessTACdefault ?: "") {
                    onUpdate(app.copy(contactlessTACdefault = it))
                }
                AppField("Contactless TAC Online", app.contactlessTAConline ?: "") {
                    onUpdate(app.copy(contactlessTAConline = it))
                }
                AppField("Contactless TAC Denial", app.contactlessTACdenial ?: "") {
                    onUpdate(app.copy(contactlessTACdenial = it))
                }
                AppField("TDOL Default", app.TDOLdefault ?: "") {
                    onUpdate(app.copy(TDOLdefault = it))
                }
                AppField("DF8117", app.DF8117 ?: "") {
                    onUpdate(app.copy(DF8117 = it))
                }
                AppField("DF8118", app.DF8118 ?: "") {
                    onUpdate(app.copy(DF8118 = it))
                }
                AppField("DF8119", app.DF8119 ?: "") {
                    onUpdate(app.copy(DF8119 = it))
                }
                AppField("DF811F", app.DF811F ?: "") {
                    onUpdate(app.copy(DF811F = it))
                }
                AppField("DF8120", app.DF8120 ?: "") {
                    onUpdate(app.copy(DF8120 = it))
                }
                AppField("DF8121", app.DF8121 ?: "") {
                    onUpdate(app.copy(DF8121 = it))
                }
                AppField("DF8122", app.DF8122 ?: "") {
                    onUpdate(app.copy(DF8122 = it))
                }
                AppField("DF55", app.DF55 ?: "") {
                    onUpdate(app.copy(DF55 = it))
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
fun AppField(label: String, value: String, keyboardType: KeyboardType = KeyboardType.Text, onValueChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        modifier = Modifier.fillMaxWidth(),
        keyboardOptions = KeyboardOptions.Default.copy(keyboardType = keyboardType),
        singleLine = true
    )
}