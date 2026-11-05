package com.company.pos

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.company.pos.di.AppModule
import com.company.pos.ui.designsystem.ClampedFontScale
import com.company.pos.ui.payment.PaymentRoute
import com.company.pos.ui.payment.PaymentViewModel
import com.company.pos.ui.payment.PaymentViewModelFactory
import com.company.pos.ui.theme.PosTheme

class MainActivity : ComponentActivity() {
    private val viewModel: PaymentViewModel by viewModels {
        PaymentViewModelFactory(
            pipeline = AppModule.provideBiometricPipeline(applicationContext),
            repository = AppModule.provideBiometricRepository(),
            amounts = AppModule.provideAmountProvider(),
        )
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        WindowCompat.getInsetsController(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.systemBars())
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)

        setContent {
            PosTheme {
                ClampedFontScale {
                    PaymentRoute(viewModel)
                }
            }
        }
    }
}
