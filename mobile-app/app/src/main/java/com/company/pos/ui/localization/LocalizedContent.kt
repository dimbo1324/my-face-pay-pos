package com.company.pos.ui.localization

import android.content.Context
import android.content.ContextWrapper
import android.content.res.Configuration
import android.content.res.Resources
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import com.company.pos.domain.AppLanguage

/**
 * Switches the language of everything inside [content] instantly, without recreating the
 * activity — the camera keeps running while a customer changes the language.
 *
 * Only resources are swapped; the wrapped context is still the activity, so permission
 * launchers, lifecycle owners and dialogs keep working.
 */
@Composable
fun LocalizedContent(
    language: AppLanguage,
    content: @Composable () -> Unit,
) {
    val baseContext = LocalContext.current
    val baseConfiguration = LocalConfiguration.current
    val configuration =
        remember(language, baseConfiguration) {
            Configuration(baseConfiguration).apply {
                setLocale(language.locale)
                setLayoutDirection(language.locale)
            }
        }
    val context =
        remember(baseContext, configuration) {
            LocalizedContext(baseContext, baseContext.createConfigurationContext(configuration).resources)
        }

    CompositionLocalProvider(
        LocalContext provides context,
        LocalConfiguration provides configuration,
        content = content,
    )
}

private class LocalizedContext(
    base: Context,
    private val localizedResources: Resources,
) : ContextWrapper(base) {
    override fun getResources(): Resources = localizedResources
}
