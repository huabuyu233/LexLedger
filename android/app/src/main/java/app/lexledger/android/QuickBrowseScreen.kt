package app.lexledger.android

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun QuickEntryButton(state: LedgerUiState, viewModel: LedgerViewModel) {
    OutlinedButton(
        onClick = { viewModel.quickBrowse(QuickAction.RESUME) },
        enabled = !state.studyBusy && !state.bookBusy,
        border = BorderStroke(1.dp, LedgerLine),
        shape = RoundedCornerShape(12.dp),
        contentPadding = PaddingValues(horizontal = 14.dp),
        modifier = Modifier.height(44.dp),
    ) { Text("快速刷词", fontWeight = FontWeight.SemiBold, maxLines = 1) }
}

@Composable
fun QuickBrowseScreen(book: String, state: QuickBrowseState, vm: LedgerViewModel, tablet: Boolean) {
    BackHandler(onBack = vm::closeQuickBrowse)
    val frame = state.frame
    val inset = if (tablet) 32.dp else 18.dp
    Column(Modifier.fillMaxSize().screenEnter(), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = inset, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text("快速刷词", color = LedgerInk, fontSize = 19.sp, fontWeight = FontWeight.Bold)
                Text(book, color = LedgerMuted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            TextButton(onClick = vm::closeQuickBrowse) { Text("退出刷词") }
        }
        HorizontalDivider(color = LedgerLine)
        if (frame?.word == null) {
            Column(
                Modifier.fillMaxSize().padding(inset),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                when {
                    state.busy -> CircularProgressIndicator()
                    state.error != null -> {
                        Text(state.error, color = LedgerRed)
                        TextButton(onClick = { vm.quickBrowse(QuickAction.RESUME) }) { Text("重新读取") }
                    }
                    else -> Text("本书的单词已全部斩掉，复活单词后即可刷词。", color = LedgerMuted)
                }
            }
            return
        }
        val previous = !state.busy && frame.previous != null
        val next = !state.busy && frame.next != null
        Row(
            Modifier.widthIn(max = 640.dp).fillMaxWidth().padding(horizontal = inset, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text("${frame.position} / ${frame.total}", color = LedgerMuted, fontSize = 14.sp)
            LinearProgressIndicator(
                progress = { frame.position.toFloat() / frame.total },
                color = LedgerBlue, trackColor = LedgerBlueSoft, modifier = Modifier.weight(1f),
            )
            TextButton(
                enabled = previous,
                onClick = { vm.quickBrowse(QuickAction.RESTART) },
            ) { Text("从头开始") }
        }
        Box(
            Modifier.weight(1f).fillMaxWidth().pointerInput(previous, next, frame.position) {
                var distance = 0f
                val threshold = 52.dp.toPx()
                detectHorizontalDragGestures(
                    onDragStart = { distance = 0f },
                    onHorizontalDrag = { change, amount -> change.consume(); distance += amount },
                    onDragEnd = {
                        if (distance < -threshold && next) vm.quickBrowse(QuickAction.NEXT)
                        if (distance > threshold && previous) vm.quickBrowse(QuickAction.PREVIOUS)
                    },
                )
            },
            contentAlignment = Alignment.TopCenter,
        ) {
            key(frame.position) {
                Column(
                    Modifier.widthIn(max = 680.dp).fillMaxWidth().verticalScroll(rememberScrollState())
                        .padding(horizontal = inset, vertical = 20.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Spacer(Modifier.height(if (tablet) 42.dp else 16.dp))
                    Text(
                        frame.word, color = LedgerBlueDark, fontFamily = FontFamily.Serif,
                        fontWeight = FontWeight.Bold, fontSize = if (tablet) 60.sp else 40.sp,
                        lineHeight = if (tablet) 70.sp else 48.sp, textAlign = TextAlign.Center,
                        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }
                            .clickable(enabled = !state.busy, onClickLabel = "切换释义") { vm.quickBrowse(QuickAction.PEEK) }
                            .padding(vertical = 8.dp),
                    )
                    FilledTonalButton(
                        onClick = { vm.quickBrowse(QuickAction.PEEK) }, enabled = !state.busy,
                        colors = ButtonDefaults.filledTonalButtonColors(containerColor = LedgerBlueSoft, contentColor = LedgerBlueDark),
                    ) { Text(if (frame.details == null) "查看释义" else "收起释义") }
                    frame.details?.let { word ->
                        Column(
                            Modifier.screenEnter(6, 160),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            if (word.phoneticLine.isNotBlank()) Text(word.phoneticLine, color = LedgerMuted, textAlign = TextAlign.Center)
                            Text(word.meaning?.takeIf { it.isNotBlank() } ?: "暂无释义", color = LedgerInk,
                                fontSize = 20.sp, lineHeight = 30.sp, textAlign = TextAlign.Center)
                            if (!word.note.isNullOrBlank()) Text(word.note, color = LedgerMuted, textAlign = TextAlign.Center)
                        }
                    }
                }
            }
        }
        HorizontalDivider(color = LedgerLine)
        Row(
            Modifier.widthIn(max = 760.dp).fillMaxWidth().padding(horizontal = inset, vertical = 14.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            OutlinedButton(
                onClick = { vm.quickBrowse(QuickAction.PREVIOUS) }, enabled = previous,
                modifier = Modifier.weight(1f).height(50.dp), shape = RoundedCornerShape(12.dp),
                contentPadding = PaddingValues(horizontal = 12.dp),
            ) {
                Icon(painterResource(R.drawable.ic_chevron_left), null, Modifier.size(20.dp))
                Text(if (tablet && frame.previous != null) frame.previous else "上一词", maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (frame.next != null) {
                BlueActionButton(
                    text = if (tablet) frame.next else "下一词", height = 50, trailingArrow = true,
                    modifier = Modifier.weight(1f), enabled = next, onClick = { vm.quickBrowse(QuickAction.NEXT) },
                )
            } else {
                BlueActionButton("完成刷词", onClick = vm::closeQuickBrowse, modifier = Modifier.weight(1f), height = 50)
            }
        }
    }
}
