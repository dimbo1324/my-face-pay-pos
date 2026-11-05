package com.company.pos.ui.payment

import android.Manifest
import android.content.pm.PackageManager
import android.content.res.Configuration
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import com.company.pos.ui.components.CameraPreview
import com.company.pos.ui.payment.components.PermissionScreen
import com.company.pos.ui.payment.components.ServiceSheet
import java.util.Locale

/** Склеивает ViewModel, разрешение камеры, камеру и служебное меню. */
@Composable
fun PaymentRoute(viewModel: PaymentViewModel) {
    val state by viewModel.state.collectAsState()
    val context = LocalContext.current

    val locale = remember(state.language) { Locale(state.language) }
    val baseConfiguration = LocalConfiguration.current
    val configuration = remember(locale, baseConfiguration) {
        Configuration(baseConfiguration).apply {
            setLocale(locale)
        }
    }
    val localizedContext = remember(context, configuration) {
        context.createConfigurationContext(configuration)
    }

    CompositionLocalProvider(
        LocalConfiguration provides configuration,
        LocalContext provides localizedContext
    ) {
        var granted by remember {
            mutableStateOf(
                ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                    PackageManager.PERMISSION_GRANTED
            )
        }
        val launcher = rememberLauncherForActivityResult(
            ActivityResultContracts.RequestPermission()
        ) { granted = it }

        LaunchedEffect(Unit) {
            if (!granted) launcher.launch(Manifest.permission.CAMERA)
        }

        var showService by remember { mutableStateOf(false) }
        var showDebugFace by remember { mutableStateOf(false) }

        if (!granted) {
            PermissionScreen(onRequest = { launcher.launch(Manifest.permission.CAMERA) })
        } else {
            PaymentScreen(
                state = state,
                showDebugFace = showDebugFace,
                onServiceRequested = { showService = true },
                camera = { CameraPreview(onFrameAvailable = viewModel::onFrame) },
            )
            if (showService) {
                ServiceSheet(
                    showDebugFace = showDebugFace,
                    onDebugFaceChange = { showDebugFace = it },
                    onNewCustomer = viewModel::reset,
                    currentLanguage = state.language,
                    onLanguageChange = viewModel::setLanguage,
                    currentCurrency = state.currency,
                    onCurrencyChange = viewModel::setCurrency,
                    onDismiss = { showService = false },
                )
            }
        }
    }
}