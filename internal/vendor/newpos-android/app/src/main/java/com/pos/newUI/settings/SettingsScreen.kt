package com.pos.newUI.settings

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowCircleDown
import androidx.compose.material.icons.filled.Cached
import androidx.compose.material.icons.filled.CloudQueue
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Downloading
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.NotificationsNone
import androidx.compose.material.icons.filled.StarOutline
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.lifecycleScope
import com.pos.R
import com.pos.common
import com.pos.newUI.AppState
import com.pos.newUI.Screen
import com.pos.newUI.getFirstAllowed
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.launch

@Composable
fun SettingsScreen() {
    AppState.setAppTitle("Settings")
    BackHandler {
        common?.core?.let { getFirstAllowed(it.getConfig()) }?.let { AppState.setActiveScreen(it) }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp)
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        SettingsMenuItem(
            drawableResId = R.drawable.config_black,
            label = "Edit Config",
            onClick = { AppState.setActiveScreen(Screen.EditConfig) }
        )
        SettingsMenuItem(
            drawableResId = R.drawable.master_key_black,
            label = "Master Key",
            onClick = { AppState.setActiveScreen(Screen.MasterKey) }
        )
        SettingsMenuItem(
            drawableResId = R.drawable.load_keys_black,
            label = "Load Keys",
            onClick = {
                AppState.setActiveScreen(Screen.WorkingKeys)
            }
        )
        SettingsMenuItem(
            drawableResId = R.drawable.clear_history_black,
            label = "Clear transaction history",
            onClick = {
                GlobalScope.launch(Dispatchers.Main) {
                    try {
                        common!!.core.clearHistory { v1, v2 -> common?.showInfoScreen(v1, v2) }
                    } catch (e: Exception) {
                        e.printStackTrace()
                        AppState.showError(e.localizedMessage)
                    }
                }
            }
        )
        SettingsMenuItem(
            drawableResId = R.drawable.clear_cash_black,
            label = "Clear cache",
            onClick = {
                GlobalScope.launch(Dispatchers.Main) {
                    try {
                        common!!.core.clearCache { v1, v2 -> common?.showInfoScreen(v1, v2) }
                    } catch (e: Exception) {
                        e.printStackTrace()
                        AppState.showError(e.localizedMessage)
                    }
                }
            }
        )
        SettingsMenuItem(
            drawableResId = null,
            defaultIcon = Icons.Default.CloudQueue,
            label = "Check connection",
            onClick = {
                GlobalScope.launch(Dispatchers.Main) {
                    try {
                        common!!.core.checkConnection { v1, v2 -> common?.showInfoScreen(v1, v2) }
                    } catch (e: Exception) {
                        e.printStackTrace()
                        AppState.showError(e.localizedMessage)
                    }
                }
            }
        )
        SettingsMenuItem(
            drawableResId = null,
            defaultIcon = Icons.Default.NotificationsNone,
            label = "System log",
            onClick = {
                AppState.setActiveScreen(Screen.SystemLog)
            }
        )

        SettingsMenuItem(
            drawableResId = null,
            defaultIcon = Icons.Default.Downloading,
            label = "Receive config",
            onClick = {
                GlobalScope.launch(Dispatchers.Main) {
                    try {
                        common!!.core.receiveConfig { v1, v2 -> common?.showInfoScreen(v1, v2) }
                        AppState.refreshConfig()
                    } catch (e: Exception) {
                        e.printStackTrace()
                        AppState.showError(e.localizedMessage)
                    }
                }
            }
        )

        SettingsMenuItem(
            drawableResId = null,
            defaultIcon = Icons.Default.Cached,
            label = "Renew SSL certificate",
            onClick = {
                GlobalScope.launch(Dispatchers.Main) {
                    try {
                        common!!.core.renewCert { v1, v2 -> common?.showInfoScreen(v1, v2) }
                    } catch (e: Exception) {
                        e.printStackTrace()
                        AppState.showError(e.localizedMessage)
                    }
                }
            }
        )
    }
}

@Composable
fun SettingsMenuItem(
    drawableResId: Int? = null,
    defaultIcon: androidx.compose.ui.graphics.vector.ImageVector? = null,
    label: String,
    onClick: () -> Unit
) {
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .height(45.dp)
            .clickable(onClick = onClick),
        elevation = CardDefaults.cardElevation(8.dp),
        shape = MaterialTheme.shapes.medium
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(10.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            if (drawableResId != null) {
                Icon(
                    painter = painterResource(id = drawableResId),
                    contentDescription = null,
                    tint = Color.Unspecified,
                    modifier = Modifier.size(35.dp)
                )
            } else if (defaultIcon != null) {
                Icon(
                    imageVector = defaultIcon,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(32.dp)
                )
            }
            Spacer(modifier = Modifier.width(16.dp))
            Text(
                text = label,
                fontSize = 18.sp,
                fontWeight = FontWeight.Bold,
                color = MaterialTheme.colorScheme.onSurface
            )
        }
    }
}


@Preview(showBackground = true)
@Composable
fun PreviewSettingsScreen() {
    SettingsScreen()
}