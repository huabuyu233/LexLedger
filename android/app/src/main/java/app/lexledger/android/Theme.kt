package app.lexledger.android

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.shape.RoundedCornerShape

enum class Appearance(val title: String) {
    SYSTEM("跟随系统"), LIGHT("浅色"), DARK("深色")
}

class AppearanceControl(val mode: Appearance, val select: (Appearance) -> Unit)
val LocalAppearance = staticCompositionLocalOf { AppearanceControl(Appearance.SYSTEM) {} }

private val Light = lightColorScheme(
    primary = Color(0xFF2E5BD8), onPrimary = Color.White,
    primaryContainer = Color(0xFFEAF1FF), onPrimaryContainer = Color(0xFF244EBF),
    secondary = Color(0xFF244EBF), onSecondary = Color.White,
    background = Color(0xFFF6F8FC), onBackground = Color(0xFF10203E),
    surface = Color.White, onSurface = Color(0xFF10203E),
    surfaceVariant = Color(0xFFF1F5FA), onSurfaceVariant = Color(0xFF5A6B84),
    outline = Color(0xFF77859A), outlineVariant = Color(0xFFDDE4EF),
    error = Color(0xFFBB333A), onError = Color.White,
    tertiary = Color(0xFF13794C), tertiaryContainer = Color(0xFFFFF7E5),
    onTertiaryContainer = Color(0xFF95600A),
)

private val Dark = darkColorScheme(
    primary = Color(0xFF99BDFF), onPrimary = Color(0xFF092550),
    primaryContainer = Color(0xFF233E65), onPrimaryContainer = Color(0xFFB9D2FF),
    secondary = Color(0xFFB9D2FF), onSecondary = Color(0xFF10203E),
    background = Color(0xFF101925), onBackground = Color(0xFFDEEBFF),
    surface = Color(0xFF182334), onSurface = Color(0xFFDEEBFF),
    surfaceVariant = Color(0xFF22324A), onSurfaceVariant = Color(0xFFADBED6),
    surfaceContainerLowest = Color(0xFF101925), surfaceContainerLow = Color(0xFF152032),
    surfaceContainer = Color(0xFF1D2C41), surfaceContainerHigh = Color(0xFF23344C),
    surfaceContainerHighest = Color(0xFF2C3E55),
    outline = Color(0xFF899DBB), outlineVariant = Color(0xFF374B66),
    error = Color(0xFFFFA0A2), onError = Color(0xFF570C16),
    tertiary = Color(0xFF6CDEB3), tertiaryContainer = Color(0xFF433520),
    onTertiaryContainer = Color(0xFFFFCD72),
)

val LedgerBlue: Color @Composable get() = MaterialTheme.colorScheme.primary
val LedgerOnBlue: Color @Composable get() = MaterialTheme.colorScheme.onPrimary
val LedgerBlueDark: Color @Composable get() = MaterialTheme.colorScheme.onPrimaryContainer
val LedgerBlueSoft: Color @Composable get() = MaterialTheme.colorScheme.primaryContainer
val LedgerInk: Color @Composable get() = MaterialTheme.colorScheme.onSurface
val LedgerMuted: Color @Composable get() = MaterialTheme.colorScheme.onSurfaceVariant
val LedgerLine: Color @Composable get() = MaterialTheme.colorScheme.outlineVariant
val LedgerCanvas: Color @Composable get() = MaterialTheme.colorScheme.background
val LedgerHead: Color @Composable get() = MaterialTheme.colorScheme.surfaceVariant
val LedgerPaper: Color @Composable get() = MaterialTheme.colorScheme.surface
val LedgerRed: Color @Composable get() = MaterialTheme.colorScheme.error
val LedgerGreen: Color @Composable get() = MaterialTheme.colorScheme.tertiary
val LedgerGold: Color @Composable get() = MaterialTheme.colorScheme.onTertiaryContainer
val LedgerGoldSoft: Color @Composable get() = MaterialTheme.colorScheme.tertiaryContainer
val LedgerErrorSoft: Color @Composable get() = MaterialTheme.colorScheme.errorContainer
val LedgerOnErrorSoft: Color @Composable get() = MaterialTheme.colorScheme.onErrorContainer

// Filled actions use white labels in both palettes.
val LedgerActionBlue = Color(0xFF2859BE)
val LedgerActionRed = Color(0xFFBE3F46)
val LedgerActionGreen = Color(0xFF117956)
val LedgerTan = Color(0xFF806843)

private val LedgerTypography = Typography(
    displaySmall = TextStyle(
        fontFamily = FontFamily.Serif,
        fontWeight = FontWeight.Bold,
        fontSize = 34.sp,
        lineHeight = 40.sp,
        letterSpacing = (-0.4).sp,
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.Serif,
        fontWeight = FontWeight.Bold,
        fontSize = 26.sp,
        lineHeight = 32.sp,
        letterSpacing = (-0.2).sp,
    ),
    headlineSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 22.sp,
        lineHeight = 28.sp,
    ),
    titleLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 20.sp,
        lineHeight = 26.sp,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 22.sp,
    ),
    bodyLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontSize = 16.sp,
        lineHeight = 24.sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontSize = 14.sp,
        lineHeight = 21.sp,
    ),
    bodySmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontSize = 12.sp,
        lineHeight = 18.sp,
    ),
    labelLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 14.sp,
        lineHeight = 20.sp,
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
    ),
)

private val LedgerShapes = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(10.dp),
    medium = RoundedCornerShape(14.dp),
    large = RoundedCornerShape(20.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

@Composable
fun LexLedgerTheme(content: @Composable () -> Unit) {
    val context = LocalContext.current
    val prefs = remember(context) { context.getSharedPreferences("appearance", 0) }
    var mode by remember(prefs) {
        mutableStateOf(Appearance.entries.find { it.name == prefs.getString("mode", null) } ?: Appearance.SYSTEM)
    }
    val dark = when (mode) {
        Appearance.SYSTEM -> isSystemInDarkTheme()
        Appearance.DARK -> true
        Appearance.LIGHT -> false
    }
    val control = remember(mode, prefs) {
        AppearanceControl(mode) {
            mode = it
            prefs.edit().putString("mode", it.name).apply()
        }
    }
    CompositionLocalProvider(LocalAppearance provides control) {
        MaterialTheme(
            colorScheme = if (dark) Dark else Light,
            typography = LedgerTypography,
            shapes = LedgerShapes,
            content = content,
        )
    }
}
