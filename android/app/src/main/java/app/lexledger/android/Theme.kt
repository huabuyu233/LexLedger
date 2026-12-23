package app.lexledger.android

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.shape.RoundedCornerShape

val LedgerBlue = Color(0xFF2E5BD8)
val LedgerBlueDark = Color(0xFF244EBF)
val LedgerBlueSoft = Color(0xFFEAF1FF)
val LedgerInk = Color(0xFF10203E)
val LedgerMuted = Color(0xFF66758F)
val LedgerLine = Color(0xFFDDE4EF)
val LedgerCanvas = Color(0xFFF6F8FC)
val LedgerHead = Color(0xFFF1F5FA)
val LedgerRed = Color(0xFFE5484D)
val LedgerGreen = Color(0xFF20A567)
val LedgerTan = Color(0xFFB3A07D)
val LedgerGold = Color(0xFFE9A21B)

private val LedgerColors = lightColorScheme(
    primary = LedgerBlue,
    onPrimary = Color.White,
    primaryContainer = LedgerBlueSoft,
    onPrimaryContainer = LedgerBlueDark,
    secondary = LedgerBlueDark,
    onSecondary = Color.White,
    background = LedgerCanvas,
    onBackground = LedgerInk,
    surface = Color.White,
    onSurface = LedgerInk,
    surfaceVariant = LedgerHead,
    onSurfaceVariant = LedgerMuted,
    outline = LedgerLine,
    error = LedgerRed,
    onError = Color.White,
)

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
    MaterialTheme(
        colorScheme = LedgerColors,
        typography = LedgerTypography,
        shapes = LedgerShapes,
        content = content,
    )
}
