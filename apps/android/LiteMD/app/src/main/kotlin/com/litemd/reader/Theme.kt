package com.litemd.reader

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

/** 设计稿「纸墨与朱印」的语义色板。 */
data class LiteColors(
    val background: Color,
    val surface: Color,
    val surface2: Color,
    val text: Color,
    val muted: Color,
    val line: Color,
    val primary: Color,
    val primaryStrong: Color,
    val primaryInk: Color,
    val accent: Color,
    val success: Color,
    val danger: Color,
    val readingPaper: Color,
    val readingInk: Color,
    val readingMuted: Color,
    val readingRule: Color,
    val hero: Color,
    val heroInk: Color,
    val heroMuted: Color,
    val heroLine: Color,
    val heroAccent: Color,
)

val LightLiteColors = LiteColors(
    background = Color(0xFFF3F0E9),
    surface = Color(0xFFFBF9F4),
    surface2 = Color(0xFFEAE5DA),
    text = Color(0xFF23211D),
    muted = Color(0xFF625A4E),
    line = Color(0xFFD8D0C1),
    primary = Color(0xFFB0442C),
    primaryStrong = Color(0xFF8E3522),
    primaryInk = Color(0xFFFFF7F0),
    accent = Color(0xFF2F5D6F),
    success = Color(0xFF3C6A48),
    danger = Color(0xFFA63B2E),
    readingPaper = Color(0xFFFBF9F4),
    readingInk = Color(0xFF26231E),
    readingMuted = Color(0xFF72695C),
    readingRule = Color(0xFFE3DCCD),
    hero = Color(0xFF26221C),
    heroInk = Color(0xFFF7F1E5),
    heroMuted = Color(0xFFB9AE9D),
    heroLine = Color(0xFF453D31),
    heroAccent = Color(0xFFE0785C),
)

val DarkLiteColors = LiteColors(
    background = Color(0xFF171511),
    surface = Color(0xFF201D18),
    surface2 = Color(0xFF2A261F),
    text = Color(0xFFF1EBE0),
    muted = Color(0xFFABA193),
    line = Color(0xFF3E382E),
    primary = Color(0xFFE0785C),
    primaryStrong = Color(0xFFF2A083),
    primaryInk = Color(0xFF1E130E),
    accent = Color(0xFF8AB4C2),
    success = Color(0xFF86B18F),
    danger = Color(0xFFE27D6E),
    readingPaper = Color(0xFF1B1813),
    readingInk = Color(0xFFEDE7DB),
    readingMuted = Color(0xFFA59C8D),
    readingRule = Color(0xFF3A342A),
    hero = Color(0xFF26221C),
    heroInk = Color(0xFFF7F1E5),
    heroMuted = Color(0xFFB9AE9D),
    heroLine = Color(0xFF453D31),
    heroAccent = Color(0xFFE0785C),
)

val LocalLiteColors = staticCompositionLocalOf { LightLiteColors }

object LiteType {
    val serif = FontFamily.Serif
    val sans = FontFamily.SansSerif
    val mono = FontFamily.Monospace
}

@Composable
fun LiteMdTheme(theme: ThemePreference, content: @Composable () -> Unit) {
    val systemDark = isSystemInDarkTheme()
    val dark = when (theme) {
        ThemePreference.Light -> false
        ThemePreference.Dark -> true
        ThemePreference.System -> systemDark
    }
    val colors = if (dark) DarkLiteColors else LightLiteColors
    val scheme = if (dark) {
        darkColorScheme(
            primary = colors.primary,
            onPrimary = colors.primaryInk,
            background = colors.background,
            onBackground = colors.text,
            surface = colors.surface,
            onSurface = colors.text,
            surfaceVariant = colors.surface2,
            onSurfaceVariant = colors.muted,
            outline = colors.line,
        )
    } else {
        lightColorScheme(
            primary = colors.primary,
            onPrimary = colors.primaryInk,
            background = colors.background,
            onBackground = colors.text,
            surface = colors.surface,
            onSurface = colors.text,
            surfaceVariant = colors.surface2,
            onSurfaceVariant = colors.muted,
            outline = colors.line,
        )
    }
    val typography = Typography(
        bodyLarge = TextStyle(fontFamily = LiteType.serif, fontSize = 16.5.sp, lineHeight = 30.sp, color = colors.text),
        bodyMedium = TextStyle(fontFamily = LiteType.sans, fontSize = 14.sp, lineHeight = 22.sp, color = colors.text),
        bodySmall = TextStyle(fontFamily = LiteType.sans, fontSize = 12.sp, lineHeight = 18.sp, color = colors.muted),
        titleLarge = TextStyle(fontFamily = LiteType.serif, fontSize = 31.sp, lineHeight = 40.sp, fontWeight = FontWeight.Medium, color = colors.text),
        titleMedium = TextStyle(fontFamily = LiteType.sans, fontSize = 17.sp, lineHeight = 24.sp, fontWeight = FontWeight.SemiBold, color = colors.text),
        titleSmall = TextStyle(fontFamily = LiteType.sans, fontSize = 15.sp, lineHeight = 21.sp, fontWeight = FontWeight.SemiBold, color = colors.text),
        labelLarge = TextStyle(fontFamily = LiteType.sans, fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold),
        labelMedium = TextStyle(fontFamily = LiteType.sans, fontSize = 12.sp, lineHeight = 16.sp, color = colors.muted),
        labelSmall = TextStyle(fontFamily = LiteType.sans, fontSize = 11.sp, lineHeight = 15.sp, color = colors.muted),
    )
    CompositionLocalProvider(LocalLiteColors provides colors) {
        MaterialTheme(colorScheme = scheme, typography = typography, content = content)
    }
}
