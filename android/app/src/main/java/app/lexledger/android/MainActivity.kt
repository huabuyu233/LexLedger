package app.lexledger.android

import android.content.Context
import android.content.res.Configuration
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.Icon
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.luminance
import androidx.core.view.WindowCompat
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.viewmodel.compose.viewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            LexLedgerTheme {
                val dark = LedgerPaper.luminance() < 0.5f
                SideEffect {
                    val bars = WindowCompat.getInsetsController(window, window.decorView)
                    bars.isAppearanceLightStatusBars = !dark
                    bars.isAppearanceLightNavigationBars = !dark
                }
                LexLedgerRoot()
            }
        }
    }
}

private fun readImportFile(context: Context, uri: Uri): Result<Pair<String, ByteArray>> = runCatching {
    val displayName = try {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) cursor.getString(0) else null
        }
    } catch (_: Exception) {
        null
    }
    val name = displayName?.takeIf { it.isNotBlank() }
        ?: uri.lastPathSegment?.substringAfterLast('/')?.takeIf { it.isNotBlank() }
        ?: "词书.txt"
    val bytes = context.contentResolver.openInputStream(uri)?.use { input ->
        val output = ByteArrayOutputStream()
        val buffer = ByteArray(8192)
        var total = 0
        while (true) {
            val count = input.read(buffer)
            if (count < 0) break
            total += count
            if (total > 60 * 1024 * 1024) {
                throw IllegalArgumentException("文件超过 60 MB，请拆分后再导入")
            }
            output.write(buffer, 0, count)
        }
        output.toByteArray()
    } ?: throw IllegalArgumentException("无法打开所选文件")
    if (bytes.isEmpty()) throw IllegalArgumentException("所选文件为空")
    name to bytes
}

@Composable
private fun LexLedgerRoot(vm: LedgerViewModel = viewModel()) {
    val state by vm.state.collectAsState()
    val configuration = LocalConfiguration.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val isTablet = configuration.smallestScreenWidthDp >= 600
    val isLandscape = configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
    val drawerState = rememberDrawerState(DrawerValue.Closed)
    var showSettings by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(vm) {
        while (true) {
            vm.backupDue()
            delay(30_000)
            if (!showSettings && drawerState.isClosed) vm.checkInBackground()
        }
    }

    val importLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            scope.launch {
                val result = withContext(Dispatchers.IO) {
                    readImportFile(context, uri)
                }
                result.onSuccess { (name, bytes) ->
                    vm.prepareImport(name, bytes)
                }.onFailure { failure ->
                    vm.reportImportError(
                        failure.message?.takeIf { it.contains("MB") || it.contains("空") || it.contains("打开") }
                            ?: "无法读取所选文件",
                    )
                }
            }
        }
    }

    fun pickFile() {
        importLauncher.launch(arrayOf("*/*"))
    }

    LaunchedEffect(isTablet) {
        if (isTablet) vm.ensureTabletStudy() else vm.ensurePhoneStudy()
    }

    LaunchedEffect(isTablet, isLandscape) {
        if (isTablet && !isLandscape) drawerState.snapTo(DrawerValue.Closed)
    }

    LaunchedEffect(state.notice) {
        if (state.notice != null) {
            delay(3200)
            vm.clearNotice()
        }
    }

    if (isTablet && !isLandscape) {
        Surface(modifier = Modifier.fillMaxSize().background(LedgerPaper)) {
            Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
                TabletRotateScreen()
            }
        }
        return
    }

    Surface(modifier = Modifier.fillMaxSize().background(LedgerPaper)) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(LedgerPaper)
                .windowInsetsPadding(WindowInsets.safeDrawing),
        ) {
            when {
                state.loading && state.books.isEmpty() -> {
                    Column(
                        modifier = Modifier.fillMaxSize().background(LedgerPaper),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_book_logo),
                            contentDescription = null,
                            tint = Color.Unspecified,
                            modifier = Modifier.size(62.dp),
                        )
                        Spacer(Modifier.height(18.dp))
                        CircularProgressIndicator(color = LedgerBlue, strokeWidth = 2.dp, modifier = Modifier.size(28.dp))
                        Spacer(Modifier.height(12.dp))
                        Text("正在打开单词簿…", color = LedgerMuted, fontSize = 14.sp)
                    }
                }
                state.fatalError != null -> {
                    Column(
                        modifier = Modifier.fillMaxSize().background(LedgerPaper).padding(30.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_book_logo),
                            contentDescription = null,
                            tint = Color.Unspecified,
                            modifier = Modifier.size(56.dp),
                        )
                        Spacer(Modifier.height(18.dp))
                        Text("无法打开单词簿", color = LedgerInk, fontSize = 22.sp, fontWeight = FontWeight.Bold)
                        Spacer(Modifier.height(8.dp))
                        Text(
                            state.fatalError ?: "请稍后重试",
                            color = LedgerMuted,
                            fontSize = 14.sp,
                            lineHeight = 22.sp,
                            textAlign = TextAlign.Center,
                            modifier = Modifier.widthIn(max = 420.dp),
                        )
                        Spacer(Modifier.height(22.dp))
                        BlueActionButton(
                            text = "重试",
                            onClick = { vm.retryInitialLoad() },
                            height = 46,
                        )
                    }
                }
                else -> {
                    ModalNavigationDrawer(
                        drawerState = drawerState,
                        gesturesEnabled = false,
                        drawerContent = {
                            LedgerDrawer(
                                books = state.books,
                                activeBookId = state.activeBookId,
                                onBook = { bookId ->
                                    scope.launch { drawerState.close() }
                                    vm.selectBook(bookId)
                                },
                                onPickFile = {
                                    scope.launch { drawerState.close() }
                                    pickFile()
                                },
                                onOpenSettings = {
                                    scope.launch { drawerState.close() }
                                    if (!vm.checking) showSettings = true
                                },
                                onResetBook = { bookId ->
                                    scope.launch { drawerState.close() }
                                    vm.resetBook(bookId)
                                },
                                onDeleteBook = { bookId ->
                                    scope.launch { drawerState.close() }
                                    vm.deleteBook(bookId)
                                },
                                busy = state.bookBusy,
                            )
                        },
                    ) {
                        if (isTablet) {
                            TabletApp(
                                state = state,
                                viewModel = vm,
                                onMenu = { scope.launch { drawerState.open() } },
                                onPickFile = { pickFile() },
                            )
                        } else {
                            PhoneApp(
                                state = state,
                                viewModel = vm,
                                onMenu = { scope.launch { drawerState.open() } },
                                onPickFile = { pickFile() },
                            )
                        }
                    }
                }
            }
            Column(
                modifier = Modifier.align(Alignment.BottomCenter),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                AnimatedContent(
                    targetState = state.notice,
                    transitionSpec = {
                        (fadeIn(tween(200)) + slideInVertically(tween(240, easing = LedgerMotion.EnterEase)) { it / 2 }) togetherWith
                            (fadeOut(tween(140)) + slideOutVertically(tween(180)) { it / 3 }) using SizeTransform(clip = false)
                    },
                    label = "statusNotice",
                ) { notice ->
                    if (notice != null) StatusNotice(text = notice, onDismiss = { vm.clearNotice() })
                }
                AnimatedContent(
                    targetState = state.error,
                    transitionSpec = {
                        (fadeIn(tween(200)) + slideInVertically(tween(240, easing = LedgerMotion.EnterEase)) { it / 2 }) togetherWith
                            (fadeOut(tween(140)) + slideOutVertically(tween(180)) { it / 3 }) using SizeTransform(clip = false)
                    },
                    label = "errorNotice",
                ) { error ->
                    if (error != null) ErrorNotice(text = error, onDismiss = { vm.dismissError() })
                }
            }
        }
    }

    state.sync?.let { SyncDialog(it, vm) }
    if (showSettings) {
        SettingsDialog(
            call = { method, params -> vm.call(method, params) },
            connection = vm.connection,
            syncNeedsApproval = state.syncNeedsApproval,
            onSync = { target, remember, name ->
                showSettings = false
                vm.sync(target, remember, name = name)
            },
            onReload = { vm.reloadAfterSettings() },
            close = { showSettings = false },
        )
    }

    state.importPreview?.let { preview ->
        ImportPreviewDialog(
            preview = preview,
            defaultName = state.importDefaultName,
            busy = state.importBusy,
            error = state.importError,
            onConfirm = { name, includeAnki -> vm.confirmImport(name, includeAnki) },
            onCancel = { vm.cancelImport() },
        )
    }

    state.editTarget?.let { word ->
        EditWordDialog(
            word = word,
            busy = state.editBusy,
            error = state.editError,
            onSave = { definition, note -> vm.savePersonal(word, definition, note) },
            onDismiss = { vm.dismissEditor() },
        )
    }
}
