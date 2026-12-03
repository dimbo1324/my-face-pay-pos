package com.pos.newUI.settings

import android.content.Context
import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.imageResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.pos.R
import com.pos.common
import com.pos.core.config.App
import com.pos.core.config.Config
import com.pos.core.config.General
import com.pos.core.config.Terminal
import com.pos.newUI.AppState
import com.pos.newUI.Screen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

@Composable
fun EditConfigScreen() {
    var config by remember { mutableStateOf<Config?>(null) }
    var isLogoExpanded by remember { mutableStateOf(false) }
    var isGeneralExpanded by remember { mutableStateOf(false) }
    var isTerminalExpanded by remember { mutableStateOf(false) }

    BackHandler {
        AppState.setActiveScreen(Screen.Settings)
    }

    LaunchedEffect(Unit) {

        try {
            config = common!!.core.getConfig()
        } catch (e: Exception) {
            e.printStackTrace()
            AppState.showError(e.localizedMessage)
        }
    }

    AppState.setAppTitle("Edit Config")

    Column(modifier = Modifier.fillMaxSize().padding(16.dp)) {
        LazyColumn(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {

            // Карточка General Settings
            item {
                ExpandableLogoCard(
                    title = "Logo",
                    isExpanded = isLogoExpanded,
                    onExpandToggle = { isLogoExpanded = !isLogoExpanded }
                ) {
                    LogoCard()
                }
            }

            // Карточка General Settings
            item {
                ExpandableConfigCard(
                    title = "General Settings",
                    isExpanded = isGeneralExpanded,
                    onExpandToggle = { isGeneralExpanded = !isGeneralExpanded }
                ) {
                    GeneralSettingsCard(
                        general = config?.general ?: General(),
                        onGeneralChange = { updatedGeneral ->
                            config = config?.copy(general = updatedGeneral)
                        }
                    )
                }
            }

            // Карточка Terminal Settings
            item {
                ExpandableConfigCard(
                    title = "Terminal Settings",
                    isExpanded = isTerminalExpanded,
                    onExpandToggle = { isTerminalExpanded = !isTerminalExpanded }
                ) {
                    TerminalSettingsCard(
                        terminal = config?.terminal ?: Terminal(),
                        onTerminalChange = { updatedTerminal ->
                            config = config?.copy(terminal = updatedTerminal)
                        }
                    )
                }
            }

            // Навигационные кнопки
            item {
                NavigationButton("Edit Currencies") {
                    AppState.setActiveScreen(Screen.EditCurrencies)
                }
            }
            item {
                NavigationButton("Edit EMV Apps") {
                    AppState.setActiveScreen(Screen.EditEMVApps)
                }
            }
            item {
                NavigationButton("Edit CAPK") {
                    AppState.setActiveScreen(Screen.EditCAPK)
                }
            }
        }

        // Кнопка "Save Config"
        Button(
            onClick = {
                config?.let { common!!.core.saveConfig(it) }
                AppState.refreshConfig()
                AppState.setActiveScreen(Screen.Settings)
                      },
            modifier = Modifier
                .fillMaxWidth()
                .height(60.dp)
                .padding(top = 16.dp),
            shape = RoundedCornerShape(12.dp),
            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF007AFF), contentColor = Color.White),
            elevation = ButtonDefaults.buttonElevation(8.dp)
        ) {
            Text("Save Config", style = MaterialTheme.typography.labelLarge)
        }
    }
}

@Composable
fun ExpandableLogoCard(
    title: String,
    isExpanded: Boolean,
    onExpandToggle: () -> Unit,
    content: @Composable () -> Unit
) {
    Card(
        shape = RoundedCornerShape(12.dp),
        modifier = Modifier.fillMaxWidth(),
        elevation = CardDefaults.cardElevation(8.dp),
        onClick = onExpandToggle
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.weight(1f)
                )
                IconButton(onClick = onExpandToggle) {
                    Icon(
                        imageVector = if (isExpanded) Icons.Default.KeyboardArrowUp else Icons.Default.KeyboardArrowDown,
                        contentDescription = if (isExpanded) "Collapse" else "Expand"
                    )
                }
            }

            if (isExpanded) {
                Spacer(modifier = Modifier.height(8.dp))
                content()
            }
        }
    }
}


@Composable
fun ExpandableConfigCard(
    title: String,
    isExpanded: Boolean,
    onExpandToggle: () -> Unit,
    content: @Composable () -> Unit
) {
    Card(
        shape = RoundedCornerShape(12.dp),
        modifier = Modifier.fillMaxWidth(),
        elevation = CardDefaults.cardElevation(8.dp),
        onClick = onExpandToggle
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleLarge,
                    modifier = Modifier.weight(1f)
                )
                IconButton(onClick = onExpandToggle) {
                    Icon(
                        imageVector = if (isExpanded) Icons.Default.KeyboardArrowUp else Icons.Default.KeyboardArrowDown,
                        contentDescription = if (isExpanded) "Collapse" else "Expand"
                    )
                }
            }

            if (isExpanded) {
                Spacer(modifier = Modifier.height(8.dp))
                content()
            }
        }
    }
}
@Composable
fun LogoCard() {
    val context = LocalContext.current
    val logoFile = File(context.filesDir, "logo.png")
    val coroutineScope = rememberCoroutineScope()

    var imageBitmap by remember { mutableStateOf<ImageBitmap?>(null) }

    LaunchedEffect(Unit) {
        imageBitmap = loadLogoBitmap(context, logoFile)
    }

    Column(
        verticalArrangement = Arrangement.spacedBy(12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier.fillMaxWidth()
    ) {
        Box(
            modifier = Modifier
                .width(380.dp)
                .height(120.dp)
                .background(Color.White),
            contentAlignment = Alignment.Center
        ) {
            imageBitmap?.let {
                Image(
                    bitmap = it,
                    contentDescription = "Logo",
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(4.dp),
                    contentScale = ContentScale.Fit
                )
            }
        }

        Button(
            onClick = {
                coroutineScope.launch {
                    common?.showInfoScreen("Updating Logo...", false)
                    val success = withContext(Dispatchers.IO) {
                        common?.core?.receiveLogo() ?: false
                    }
                    if (success) {
                        imageBitmap = loadLogoBitmap(context, logoFile)
                        common?.showInfoScreen("Success", true)
                    } else {
                        common?.showInfoScreen("Failed to update logo", true)
                    }
                }
            },
            shape = RoundedCornerShape(10.dp),
            elevation = ButtonDefaults.buttonElevation(defaultElevation = 8.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = Color(0xFF007AFF),
                contentColor = Color.White
            )
        ) {
            Text("Update Logo", fontSize = 16.sp)
        }
    }
}

private fun loadLogoBitmap(context: Context, logoFile: File): ImageBitmap {
    return try {
        if (logoFile.exists()) {
            val byteArray = logoFile.readBytes()
            BitmapFactory.decodeByteArray(byteArray, 0, byteArray.size)
                ?.asImageBitmap()
                ?: ImageBitmap.imageResource(context.resources, R.drawable.logo_streampay_col)
        } else {
            ImageBitmap.imageResource(context.resources, R.drawable.logo_streampay_col)
        }
    } catch (e: Exception) {
        e.printStackTrace()
        ImageBitmap.imageResource(context.resources, R.drawable.logo_streampay_col)
    }
}

@Composable
fun GeneralSettingsCard(general: General, onGeneralChange: (General) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        ConfigField("Transaction Host IP", general.transHostIp ?: "") {
            onGeneralChange(general.copy(transHostIp = it))
        }
        ConfigField("Transaction Host Port", (general.transHostPort ?: "").toString(), KeyboardType.Number) {
            onGeneralChange(general.copy(transHostPort = it.toIntOrNull()))
        }
        ConfigField("TMS Host", general.TMSHost ?: "") {
            onGeneralChange(general.copy(TMSHost = it))
        }
        ConfigField("TMS Port", (general.TMSPort ?: "").toString(), KeyboardType.Number) {
            onGeneralChange(general.copy(TMSPort = it.toIntOrNull()))
        }
        ConfigField("Currency Request Rate List", general.currency_request_rate_list ?: "") {
            onGeneralChange(general.copy(currency_request_rate_list = it))
        }
        ConfigField("Use SSL", (general.useSSL ?: "").toString(), KeyboardType.Number) {
            onGeneralChange(general.copy(useSSL = it.toIntOrNull()))
        }
        ConfigField("Allowed Operations", general.allowed_operations ?: "") {
            onGeneralChange(general.copy(allowed_operations = it))
        }
    }
}

@Composable
fun TerminalSettingsCard(terminal: Terminal, onTerminalChange: (Terminal) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        ConfigField("Terminal ID", terminal.TerminalID ?: "") {
            onTerminalChange(terminal.copy(TerminalID = it))
        }
        ConfigField("Merchant ID", terminal.MerchantID ?: "") {
            onTerminalChange(terminal.copy(MerchantID = it))
        }
        ConfigField("Terminal Capabilities", terminal.termCapabilities ?: "") {
            onTerminalChange(terminal.copy(termCapabilities = it))
        }
        ConfigField("Country Code", (terminal.termCountryCode ?: "").toString(), KeyboardType.Number) {
            onTerminalChange(terminal.copy(termCountryCode = it.toIntOrNull()))
        }
        ConfigField("MCC", (terminal.MCC ?: "").toString(), KeyboardType.Number) {
            onTerminalChange(terminal.copy(MCC = it.toIntOrNull()))
        }
        ConfigFieldExpanded("Header", terminal.header ?: "") {
            onTerminalChange(terminal.copy(header = it))
        }
    }
}

@Composable
fun ConfigField(
    label: String,
    value: String,
    keyboardType: KeyboardType = KeyboardType.Text,
    onValueChange: (String) -> Unit
) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        modifier = Modifier.fillMaxWidth(),
        keyboardOptions = KeyboardOptions.Default.copy(keyboardType = keyboardType),
        singleLine = true
    )
}

@Composable
fun ConfigFieldExpanded(
    label: String,
    value: String,
    keyboardType: KeyboardType = KeyboardType.Text,
    onValueChange: (String) -> Unit
) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        modifier = Modifier.fillMaxWidth(),
        keyboardOptions = KeyboardOptions.Default.copy(keyboardType = keyboardType),
        maxLines = 3,
    )
}

@Composable
fun NavigationButton(label: String, onClick: () -> Unit) {
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick),
        elevation = CardDefaults.cardElevation(8.dp)
    ) {
        Box(
            modifier = Modifier.padding(16.dp),
            contentAlignment = Alignment.CenterStart
        ) {
            Text(label, style = MaterialTheme.typography.bodyLarge)
        }
    }
}


@Preview(showBackground = true)
@Composable
fun PreviewEditConfigScreen() {
    EditConfigScreen()
}