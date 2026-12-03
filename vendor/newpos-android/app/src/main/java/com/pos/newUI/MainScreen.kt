package com.pos.newUI

import ConversionScreen
import EditCAPKScreen
import EditCurrenciesScreen
import EditEMVAppsScreen
import InstallmentDataScreen
import MasterKeyScreen
import RepaymentDataScreen
import SystemLogScreen
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.compose.animation.Crossfade
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CalendarMonth
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.ExitToApp
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.Paid
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.ShoppingCart
import androidx.compose.material.icons.filled.ShoppingCartCheckout
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.navigation.fragment.findNavController
import com.pos.R
import com.pos.common
import com.pos.core.config.Config
import com.pos.core.isbitset
import com.pos.core.toBits
import com.pos.newUI.operations.CancelScreen
import com.pos.newUI.operations.TransHistoryScreen
import com.pos.newUI.settings.EditConfigScreen
import com.pos.newUI.settings.SettingsScreen
import com.pos.newUI.settings.WorkingKeysScreen
import com.pos.newUI.terminal.ConversionSaleScreen
import com.pos.newUI.terminal.InstallmentScreen
import com.pos.newUI.terminal.RRNInputScreen
import com.pos.newUI.terminal.RefundScreen
import com.pos.newUI.terminal.RepaymentScreen
import com.pos.newUI.terminal.StatusScreen
import com.pos.newUI.terminal.SaleScreen
import kotlinx.coroutines.launch
import java.util.BitSet

@RequiresApi(Build.VERSION_CODES.P)
@Composable
fun MainScreen() {
    val drawerState = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val config = remember(AppState.configVersion.value) { common!!.core.getConfig() }

    ModalNavigationDrawer(
        drawerState = drawerState,
        drawerContent = {
            DrawerContent(onMenuItemClick = { screen ->
                if (AppState.currentScreen.value == screen) {
                    scope.launch { drawerState.close() }
                    return@DrawerContent
                }

                if (screen.needAuth == ADMIN) {
                    common?.showPasswordInput("Enter Admin password:") { enteredPassword ->
                        if (common?.core?.tmsCheckAdmin(common!!.md5(enteredPassword)) == true) {
                            AppState.setActiveScreen(screen)
                            scope.launch { drawerState.close() }
                        } else {
                            common?.showInfoScreen("You don't have access", true)
                        }
                    }
                } else if (screen.needAuth == MANAGER) {
                    common?.showPasswordInput("Enter Manager password:") { enteredPassword ->
                        if (common?.core?.tmsCheckOper(common!!.md5(enteredPassword)) == true) {
                            AppState.setActiveScreen(screen)
                            scope.launch { drawerState.close() }
                        } else {
                            common?.showInfoScreen("You don't have access", true)
                        }
                    }
                } else {
                    AppState.setActiveScreen(screen)
                    scope.launch { drawerState.close() }
                }
            })
        }
    ) {
        Scaffold(
            topBar = { TopBar(title = AppState.title.value, onMenuClick = { scope.launch { drawerState.open() } }) },
            content = { paddingValues ->
                Column(modifier = Modifier.padding(paddingValues)) {
                    Crossfade(targetState = AppState.currentScreen.value) { screen ->
                        if(isScreenAllowed(screen,config)) {
                            DisplayScreen(screen)
                        }else{
                            DisplayScreen(getFirstAllowed(config))
                        }
                    }
                }
            }
        )
    }
    AppState.DialogHandler()
}

fun getFirstAllowed(config : Config) : Screen {
    val allowedOperations = (config.general?.allowed_operations ?: "00").toBits()
    val maxBits = (config.general?.allowed_operations?.length ?: 0) * 4

    for (i in 1..maxBits) {
        if (!isbitset(allowedOperations, i)) continue

        val scr = when(i){
            1->Screen.Sale
            2->Screen.SaleConversion
            3->Screen.InstallmentData
            4->Screen.RepaymentData
            5->Screen.Refund
            6->Screen.Cancel

            else -> {Screen.Settings}
        }

        return if (scr.needAuth != null){
            Screen.TransHistory
        }else{
            scr
        }
    }

    return Screen.Settings
}

fun isScreenAllowed(screen: Screen, config : Config) : Boolean {
    val allowedOperations = (config.general?.allowed_operations ?: "00").toBits()
    val maxBits = (config.general?.allowed_operations?.length ?: 0) * 4

    val StartOperationScreens = setOf(
        Screen.Sale,
        Screen.SaleConversion,
        Screen.InstallmentData,
        Screen.RepaymentData,
        Screen.Refund,
        Screen.Cancel
    )

    if (screen !in StartOperationScreens) return true


    for (i in 1..maxBits) {
        if (!isbitset(allowedOperations, i)) continue

        when(i){
            1->{if(screen == Screen.Sale)return true}
            2->{if(screen == Screen.SaleConversion)return true}
            3->{if(screen == Screen.InstallmentData)return true}
            4->{if(screen == Screen.RepaymentData)return true}
            5->{if(screen == Screen.Refund)return true}
            6->{if(screen == Screen.Cancel)return true}

        }
    }

    return false
}

@RequiresApi(Build.VERSION_CODES.P)
@Composable
fun DisplayScreen(screen: Screen) {
    when (screen) {
        is Screen.Sale -> SaleScreen()
        is Screen.Settings -> SettingsScreen()
        is Screen.Status -> StatusScreen()
        is Screen.Refund -> RefundScreen()
        is Screen.Cancel -> CancelScreen()
        is Screen.RRNInput -> RRNInputScreen()
        is Screen.TransHistory -> TransHistoryScreen()
        is Screen.EditConfig -> EditConfigScreen()
        is Screen.EditCurrencies -> EditCurrenciesScreen()
        is Screen.EditEMVApps -> EditEMVAppsScreen()
        is Screen.EditCAPK -> EditCAPKScreen()
        is Screen.MasterKey -> MasterKeyScreen()
        is Screen.SystemLog -> SystemLogScreen()
        is Screen.SaleConversion -> ConversionSaleScreen()
        is Screen.Conversion -> ConversionScreen()
        is Screen.InstallmentData -> InstallmentDataScreen()
        is Screen.Installment -> InstallmentScreen()
        is Screen.RepaymentData -> RepaymentDataScreen()
        is Screen.Repayment -> RepaymentScreen()
        is Screen.WorkingKeys -> WorkingKeysScreen()
    }
}
val ADMIN = 1
val MANAGER = 2

sealed class Screen(val needAuth: Int? = null) {

    object Sale : Screen()
    object Refund : Screen(MANAGER)
    object Cancel : Screen(MANAGER)
    object SaleConversion : Screen()
    object Conversion : Screen()
    object Installment : Screen()
    object Repayment : Screen()


    object RRNInput : Screen()
    object InstallmentData : Screen()
    object RepaymentData : Screen()
    object Status : Screen()

    object TransHistory : Screen()

    object Settings : Screen(ADMIN)
    object EditConfig : Screen()
    object EditCurrencies : Screen()
    object EditEMVApps : Screen()
    object EditCAPK : Screen()
    object MasterKey : Screen()
    object SystemLog : Screen()
    object WorkingKeys : Screen()

}




@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TopBar(title: String, onMenuClick: () -> Unit) {
    TopAppBar(
        title = { Text(text = title) },
        navigationIcon = {
            IconButton(onClick = onMenuClick) {
                Icon(
                    imageVector = Icons.Default.Menu,
                    contentDescription = "Menu Icon"
                )
            }
        }
    )
}

@Composable
fun DrawerContent(onMenuItemClick: (Screen) -> Unit) {
    val config = common!!.core.getConfig()

    Column(
        modifier = Modifier
            .fillMaxHeight()
            .width(250.dp)
            .background(MaterialTheme.colorScheme.surface)
            .padding(16.dp)
            .verticalScroll(rememberScrollState())
    ) {
        Text(
            text = stringResource(id = R.string.menu_title),
            style = MaterialTheme.typography.headlineMedium,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.padding(bottom = 16.dp)
        )

        MenuCategoryHeader("Terminal")
        if(isScreenAllowed(Screen.Sale,config))MenuItem(icon = Icons.Default.ShoppingCart, label = "New Sale") { onMenuItemClick(Screen.Sale) }
        if(isScreenAllowed(Screen.SaleConversion,config))MenuItem(icon = Icons.Default.ShoppingCartCheckout, label = "New Sale With Conversion") { onMenuItemClick(Screen.SaleConversion) }
        if(isScreenAllowed(Screen.InstallmentData,config))MenuItem(icon = Icons.Default.CalendarMonth, label = "Installment Plan") { onMenuItemClick(Screen.InstallmentData) }
        if(isScreenAllowed(Screen.RepaymentData,config))MenuItem(icon = Icons.Default.Paid, label = "Repayment") { onMenuItemClick(Screen.RepaymentData) }
        if(isScreenAllowed(Screen.Refund,config))MenuItem(icon = Icons.Default.Delete, label = "Refund") { onMenuItemClick(Screen.Refund) }
        if(isScreenAllowed(Screen.Cancel,config))MenuItem(icon = Icons.Default.Refresh, label = "Cancel") { onMenuItemClick(Screen.Cancel) }

        MenuItem(icon = Icons.Default.Settings, label = "Settings") { onMenuItemClick(Screen.Settings) }

        Spacer(modifier = Modifier.height(16.dp))

        MenuCategoryHeader("Operations")
        MenuItem(icon = Icons.Default.List, label = "Transaction History") { onMenuItemClick(Screen.TransHistory) }

        Spacer(modifier = Modifier.height(16.dp))

        MenuCategoryHeader("Account")
        MenuItem(icon = Icons.Default.ExitToApp, label = "Logout") { AppState.logout() }
    }
}

@Composable
fun MenuItem(icon: ImageVector, label: String, onClick: () -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(vertical = 4.dp)
    ) {
        Spacer(modifier = Modifier.width(8.dp))
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.primary,
            modifier = Modifier
                .size(32.dp)
                .padding(2.dp)
        )
        Spacer(modifier = Modifier.width(12.dp))
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .padding(vertical = 2.dp)
        ) {
            Text(
                text = label,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurface
            )
        }
    }
}

@Composable
fun MenuCategoryHeader(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleMedium,
        color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.7f),
        modifier = Modifier.padding(vertical = 4.dp)
    )
}
