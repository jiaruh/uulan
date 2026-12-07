package com.uulan.app.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import com.uulan.app.model.Appearance
import top.yukonga.miuix.kmp.theme.ColorSchemeMode
import top.yukonga.miuix.kmp.theme.MiuixTheme
import top.yukonga.miuix.kmp.theme.ThemeController

@Composable
fun isAppearanceDark(appearance: Appearance): Boolean = when (appearance) {
    Appearance.System -> isSystemInDarkTheme()
    Appearance.Light -> false
    Appearance.Dark -> true
}

@Composable
fun UulanTheme(
    appearance: Appearance,
    content: @Composable () -> Unit,
) {
    val mode = when (appearance) {
        Appearance.System -> ColorSchemeMode.System
        Appearance.Light -> ColorSchemeMode.Light
        Appearance.Dark -> ColorSchemeMode.Dark
    }
    val controller = remember(mode) {
        ThemeController(
            colorSchemeMode = mode,
            keyColor = Color(0xFF2664EC),
        )
    }
    MiuixTheme(
        controller = controller,
        content = content,
    )
}
