package app.lexledger.android

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun PhoneApp(
    state: LedgerUiState,
    viewModel: LedgerViewModel,
    onMenu: () -> Unit,
    onPickFile: () -> Unit,
) {
    if (state.study != null) {
        PhoneStudyScreen(state, viewModel, onMenu, onPickFile)
    } else {
        PhoneLibraryScreen(state, viewModel, onMenu, onPickFile)
    }
}

@Composable
private fun PhoneBrandBar(
    studying: Boolean,
    actionLabel: String?,
    actionEnabled: Boolean = true,
    onMenu: () -> Unit,
    onAction: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(Color.White)
            .padding(start = 8.dp, end = 16.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RoundIconButton(
            iconRes = R.drawable.ic_menu,
            description = "打开菜单",
            onClick = onMenu,
        )
        BrandMark(modifier = Modifier.padding(start = 2.dp))
        Spacer(Modifier.weight(1f))
        if (actionLabel != null) {
            BlueActionButton(
                text = actionLabel,
                onClick = onAction,
                enabled = actionEnabled,
                height = 42,
                trailingArrow = !studying,
            )
        }
    }
}

@Composable
private fun PhoneLibraryScreen(
    state: LedgerUiState,
    viewModel: LedgerViewModel,
    onMenu: () -> Unit,
    onPickFile: () -> Unit,
) {
    Column(Modifier.fillMaxSize().background(Color.White)) {
        PhoneBrandBar(
            studying = false,
            actionLabel = if (state.activeBookId != null) "开始背诵" else null,
            actionEnabled = !state.studyBusy,
            onMenu = onMenu,
            onAction = { viewModel.startStudy("main", fullRows = false) },
        )
        val book = state.activeBook
        if (book == null) {
            EmptyLibrary(onPickFile)
        } else {
            Column(
                Modifier
                    .fillMaxWidth()
                    .background(Color.White)
                    .padding(horizontal = 18.dp),
            ) {
                Text(
                    book.name,
                    color = LedgerInk,
                    fontSize = 21.sp,
                    lineHeight = 27.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    "${book.wordCount} 词 · ${state.plan.due} 待复习 · ${state.plan.fresh} 未学",
                    color = LedgerMuted,
                    fontSize = 13.sp,
                )
                Spacer(Modifier.height(12.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(9.dp),
                ) {
                    ChapterDropdown(
                        chapters = book.chapters,
                        selected = state.chapter,
                        enabled = !state.studyBusy,
                        onSelect = { viewModel.onChapterChange(it) },
                        modifier = Modifier.weight(1f),
                    )
                    FilterTabs(
                        selected = state.filter,
                        enabled = !state.studyBusy,
                        onSelect = { viewModel.onFilterChange(it) },
                        modifier = Modifier.width(186.dp),
                    )
                }
                Spacer(Modifier.height(10.dp))
                LedgerSearchBox(
                    value = state.query,
                    enabled = !state.studyBusy,
                    onChange = { viewModel.onQueryChange(it) },
                    onSubmit = { viewModel.submitSearch() },
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(12.dp))
            }
            Box(
                Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .background(LedgerCanvas),
            ) {
                if (state.rows.isEmpty()) {
                    Column(
                        modifier = Modifier.fillMaxSize().padding(28.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Text(
                            if (state.query.isNotBlank()) "没有找到匹配的词条" else "这里还没有符合条件的词条",
                            color = LedgerInk,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 16.sp,
                        )
                        Spacer(Modifier.height(6.dp))
                        Text(
                            "可以换一个筛选条件或搜索词。",
                            color = LedgerMuted,
                            fontSize = 13.sp,
                        )
                    }
                } else {
                    val pages = ((state.rowsTotal + LedgerViewModel.PAGE_SIZE - 1) / LedgerViewModel.PAGE_SIZE).coerceAtLeast(1)
                    LazyColumn(
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 20.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        items(state.rows, key = { it.wordId }) { word ->
                            PhoneLibraryWordCard(
                                word = word,
                                onEdit = { viewModel.beginEdit(word) },
                                onStar = { viewModel.toggleStar(word) },
                                onCut = { viewModel.toggleCut(word) },
                            )
                        }
                        if (pages > 1) {
                            item(key = "phone-pages") {
                                Row(
                                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                                    horizontalArrangement = Arrangement.Center,
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    RoundIconButton(
                                        iconRes = R.drawable.ic_chevron_left,
                                        description = "上一页",
                                        onClick = { viewModel.changePage(-1) },
                                        enabled = state.page > 0,
                                    )
                                    Text(
                                        "${state.page + 1} / $pages",
                                        color = LedgerMuted,
                                        fontSize = 13.sp,
                                        modifier = Modifier.padding(horizontal = 10.dp),
                                    )
                                    RoundIconButton(
                                        iconRes = R.drawable.ic_chevron_right,
                                        description = "下一页",
                                        onClick = { viewModel.changePage(1) },
                                        enabled = state.page + 1 < pages,
                                    )
                                }
                            }
                        }
                    }
                }
                if (state.studyBusy) {
                    LinearProgressIndicator(
                        modifier = Modifier.fillMaxWidth().align(Alignment.TopCenter),
                        color = LedgerBlue,
                    )
                }
            }
        }
    }
}

@Composable
private fun PhoneLibraryWordCard(
    word: WordItem,
    onEdit: () -> Unit,
    onStar: () -> Unit,
    onCut: () -> Unit,
) {
    val shape = RoundedCornerShape(16.dp)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Color.White)
            .border(1.dp, LedgerLine, shape)
            .clickable(onClick = onEdit)
            .padding(horizontal = 16.dp, vertical = 14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("#${word.number}", color = LedgerMuted, fontSize = 12.sp)
            Spacer(Modifier.width(10.dp))
            Text(
                word.word,
                color = LedgerBlueDark,
                fontFamily = FontFamily.Serif,
                fontWeight = FontWeight.Bold,
                fontSize = 23.sp,
                lineHeight = 28.sp,
                modifier = Modifier.weight(1f),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            StarCircleButton(starred = word.star, onClick = onStar, size = 36)
            Spacer(Modifier.width(6.dp))
            CutPillButton(cut = word.cut, onClick = onCut, compact = true)
        }
        if (word.phoneticLine.isNotBlank()) {
            Spacer(Modifier.height(4.dp))
            Text(word.phoneticLine, color = LedgerMuted, fontSize = 12.sp)
        }
        word.meaning?.takeIf { it.isNotBlank() }?.let { meaning ->
            Spacer(Modifier.height(8.dp))
            Text(
                meaning,
                color = LedgerInk,
                fontSize = 14.sp,
                lineHeight = 21.sp,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
        word.note?.takeIf { it.isNotBlank() }?.let { note ->
            Spacer(Modifier.height(6.dp))
            Text(
                note,
                color = LedgerMuted,
                fontSize = 13.sp,
                lineHeight = 19.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
fun StarCircleButton(
    starred: Boolean,
    onClick: () -> Unit,
    size: Int = 38,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier
            .size(size.dp)
            .clip(CircleShape)
            .border(1.dp, if (starred) LedgerGold.copy(alpha = 0.7f) else LedgerLine, CircleShape)
            .background(if (starred) Color(0xFFFFF7E5) else Color.White)
            .clickable(onClick = onClick)
            .semantics { contentDescription = if (starred) "取消星标" else "标星" },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painter = painterResource(if (starred) R.drawable.ic_star_filled else R.drawable.ic_star_outline),
            contentDescription = null,
            tint = if (starred) LedgerGold else LedgerMuted,
            modifier = Modifier.size((size * 0.52f).dp),
        )
    }
}

@Composable
fun CutPillButton(
    cut: Boolean,
    onClick: () -> Unit,
    compact: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(if (compact) 10.dp else 18.dp)
    Row(
        modifier = modifier
            .height(if (compact) 36.dp else 35.dp)
            .clip(shape)
            .border(1.dp, if (cut) LedgerBlue.copy(alpha = 0.65f) else LedgerLine, shape)
            .background(if (cut) LedgerBlueSoft else Color.White)
            .clickable(onClick = onClick)
            .semantics { contentDescription = if (cut) "取消斩词" else "斩词" }
            .padding(horizontal = if (compact) 8.dp else 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_cut),
            contentDescription = null,
            tint = if (cut) LedgerBlueDark else LedgerMuted,
            modifier = Modifier.size(if (compact) 14.dp else 16.dp),
        )
        Text(
            if (cut) "已斩" else "斩",
            color = if (cut) LedgerBlueDark else LedgerMuted,
            fontSize = 13.sp,
            fontWeight = if (cut) FontWeight.SemiBold else FontWeight.Normal,
            maxLines = 1,
        )
    }
}

@Composable
fun EmptyLibrary(onPickFile: () -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(LedgerCanvas)
            .padding(horizontal = 26.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Box(
            modifier = Modifier
                .size(96.dp)
                .clip(RoundedCornerShape(28.dp))
                .background(LedgerBlueSoft),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                painter = painterResource(R.drawable.ic_book_logo),
                contentDescription = null,
                tint = Color.Unspecified,
                modifier = Modifier.size(54.dp),
            )
        }
        Spacer(Modifier.height(24.dp))
        Text("从一张词表开始", color = LedgerInk, fontSize = 24.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(10.dp))
        Text(
            "导入 TXT、CSV、TSV、Excel、JSON 或 Anki 词书。\n所有学习记录只保存在这台设备上。",
            color = LedgerMuted,
            fontSize = 14.sp,
            lineHeight = 23.sp,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(26.dp))
        BlueActionButton(
            text = "导入词书",
            onClick = onPickFile,
            height = 50,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 22.dp),
        )
        Spacer(Modifier.height(12.dp))
        Text(
            "支持 .txt / .csv / .tsv / .xlsx / .json / .apkg",
            color = LedgerMuted,
            fontSize = 12.sp,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun PhoneStudyScreen(
    state: LedgerUiState,
    viewModel: LedgerViewModel,
    onMenu: () -> Unit,
    onPickFile: () -> Unit,
) {
    val summary = state.study ?: return
    val row = state.activeRow
    val detail = row?.let { state.revealedWords[it.word.wordId] ?: it.word }
    val revealed = row != null && (state.revealedWords.containsKey(row.word.wordId) || row.word.meaning != null)
    Column(Modifier.fillMaxSize().background(Color.White)) {
        PhoneBrandBar(
            studying = true,
            actionLabel = "退出背诵",
            actionEnabled = !state.studyBusy,
            onMenu = onMenu,
            onAction = { viewModel.exitStudy() },
        )
        Column(
            Modifier
                .fillMaxWidth()
                .background(Color.White)
                .padding(horizontal = 18.dp),
        ) {
            Text(
                state.activeBook?.name ?: "单词簿",
                color = LedgerInk,
                fontSize = 21.sp,
                lineHeight = 27.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(5.dp))
            val modeLabel = if (summary.mode == "shuffled") "随机复习" else "到期复习"
            val chapterLabel = detail?.chapter?.takeIf { it.isNotBlank() } ?: "全部章节"
            Text(
                "$modeLabel · 剩余 ${summary.remaining} · $chapterLabel",
                color = LedgerMuted,
                fontSize = 14.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(12.dp))
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(6.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(Color(0xFFDCE5F4)),
            ) {
                val progress = if (summary.total > 0) summary.completed.toFloat() / summary.total else 0f
                if (progress > 0f) {
                    Box(
                        Modifier
                            .fillMaxWidth(progress.coerceIn(0f, 1f))
                            .fillMaxHeight()
                            .background(LedgerBlue),
                    )
                }
            }
            Spacer(Modifier.height(13.dp))
            HorizontalDivider(color = LedgerLine)
        }
        Box(
            Modifier
                .fillMaxWidth()
                .weight(1f)
                .background(LedgerCanvas),
        ) {
            when {
                summary.remaining == 0 -> {
                    PhoneCompletion(
                        summary = summary,
                        canMarkPreviousWrong = summary.canMarkPreviousWrong,
                        busy = state.studyBusy,
                        onCorrectPrevious = { viewModel.correctPrevious(false) },
                        onExit = { viewModel.exitStudy() },
                    )
                }
                row != null && detail != null -> {
                    val shape = RoundedCornerShape(20.dp)
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .verticalScroll(rememberScrollState())
                            .padding(16.dp),
                    ) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(shape)
                                .background(Color.White)
                                .border(1.dp, LedgerLine, shape)
                                .clickable(enabled = !revealed && !state.studyBusy) {
                                    viewModel.revealWord(row.word)
                                }
                                .padding(horizontal = 18.dp, vertical = 16.dp),
                        ) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text("#${detail.number}", color = LedgerMuted, fontSize = 14.sp)
                                Spacer(Modifier.width(8.dp))
                                val status = when {
                                    detail.cut -> "已斩"
                                    detail.history.isEmpty() -> "未学习"
                                    else -> "复习中"
                                }
                                Box(
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(Color(0xFFF0F3F8))
                                        .padding(horizontal = 9.dp, vertical = 5.dp),
                                ) {
                                    Text(status, color = LedgerInk, fontSize = 13.sp)
                                }
                                Spacer(Modifier.weight(1f))
                                StarCircleButton(
                                    starred = detail.star,
                                    onClick = { viewModel.toggleStar(detail) },
                                    size = 37,
                                )
                                Spacer(Modifier.width(8.dp))
                                CutPillButton(
                                    cut = detail.cut,
                                    onClick = { viewModel.toggleCut(detail) },
                                )
                            }
                            Spacer(Modifier.height(16.dp))
                            Text(
                                detail.word,
                                color = LedgerBlueDark,
                                fontFamily = FontFamily.Serif,
                                fontWeight = FontWeight.Bold,
                                fontSize = 36.sp,
                                lineHeight = 42.sp,
                                letterSpacing = (-0.4).sp,
                                maxLines = 3,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (detail.phoneticLine.isNotBlank()) {
                                Spacer(Modifier.height(10.dp))
                                Box(
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(20.dp))
                                        .background(LedgerBlueSoft)
                                        .padding(horizontal = 13.dp, vertical = 7.dp),
                                ) {
                                    Text(
                                        detail.phoneticLine,
                                        color = Color(0xFF2B4F96),
                                        fontSize = 14.sp,
                                        fontWeight = FontWeight.Medium,
                                    )
                                }
                            }
                            Spacer(Modifier.height(20.dp))
                            HorizontalDivider(color = LedgerLine)
                            Spacer(Modifier.height(18.dp))
                            Text("中文释义", color = LedgerMuted, fontSize = 14.sp)
                            Spacer(Modifier.height(11.dp))
                            if (!revealed) {
                                MaskedBar(Modifier.fillMaxWidth())
                                Spacer(Modifier.height(8.dp))
                                MaskedBar(Modifier.fillMaxWidth(0.82f))
                            } else {
                                Text(
                                    detail.meaning?.takeIf { it.isNotBlank() } ?: "暂无释义",
                                    color = if (detail.meaning.isNullOrBlank()) LedgerMuted else LedgerInk,
                                    fontSize = 18.sp,
                                    lineHeight = 28.sp,
                                )
                            }
                            Spacer(Modifier.height(18.dp))
                            HorizontalDivider(color = LedgerLine)
                            Spacer(Modifier.height(18.dp))
                            Text("助记", color = LedgerMuted, fontSize = 14.sp)
                            Spacer(Modifier.height(11.dp))
                            if (!revealed) {
                                MaskedBar(Modifier.fillMaxWidth())
                                Spacer(Modifier.height(8.dp))
                                MaskedBar(Modifier.fillMaxWidth(0.9f))
                            } else {
                                Text(
                                    detail.note?.takeIf { it.isNotBlank() } ?: "还没有助记，点击「改写」添加。",
                                    color = if (detail.note.isNullOrBlank()) LedgerMuted else LedgerInk,
                                    fontSize = 16.sp,
                                    lineHeight = 25.sp,
                                    fontWeight = if (detail.note.isNullOrBlank()) FontWeight.Normal else FontWeight.Medium,
                                )
                            }
                            Spacer(Modifier.height(20.dp))
                            Text(
                                if (revealed) "已揭晓 · 可点击「改写」编辑释义和助记" else "轻触遮罩或点击下方按钮揭晓",
                                color = LedgerMuted,
                                fontSize = 13.sp,
                                modifier = Modifier.fillMaxWidth(),
                                textAlign = TextAlign.Center,
                            )
                        }
                    }
                }
                else -> {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        LinearProgressIndicator(color = LedgerBlue)
                    }
                }
            }
            if (state.studyBusy) {
                LinearProgressIndicator(
                    modifier = Modifier.fillMaxWidth().align(Alignment.TopCenter),
                    color = LedgerBlue,
                )
            }
        }
        if (summary.remaining > 0) {
            Surface(color = Color.White) {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                ) {
                    HorizontalDivider(color = LedgerLine)
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TextButton(
                            onClick = { viewModel.correctPrevious(false) },
                            enabled = summary.canMarkPreviousWrong && !state.studyBusy,
                        ) {
                            Text(
                                "↶ 上一词改错",
                                color = if (summary.canMarkPreviousWrong) LedgerMuted else LedgerMuted.copy(alpha = 0.45f),
                                fontSize = 14.sp,
                            )
                        }
                    }
                    Spacer(Modifier.height(2.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        StudyActionButton(
                            label = "错误",
                            background = LedgerRed,
                            foreground = Color.White,
                            iconRes = R.drawable.ic_close,
                            enabled = row != null && !state.studyBusy,
                            onClick = { viewModel.answer(false, fullRows = false) },
                            modifier = Modifier.weight(1f),
                        )
                        StudyActionButton(
                            label = "改写",
                            background = Color(0xFFF3F5FA),
                            foreground = LedgerInk,
                            iconRes = R.drawable.ic_edit,
                            enabled = detail != null && !state.studyBusy,
                            border = true,
                            onClick = { detail?.let { viewModel.beginEdit(it) } },
                            modifier = Modifier.weight(1f),
                        )
                        StudyActionButton(
                            label = "正确",
                            background = LedgerGreen,
                            foreground = Color.White,
                            iconRes = R.drawable.ic_check,
                            enabled = row != null && !state.studyBusy,
                            onClick = { viewModel.answer(true, fullRows = false) },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun PhoneCompletion(
    summary: StudySummary,
    canMarkPreviousWrong: Boolean,
    busy: Boolean,
    onCorrectPrevious: () -> Unit,
    onExit: () -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxSize().padding(26.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        CompletionMark()
        Spacer(Modifier.height(20.dp))
        Text("这一轮背完了", color = LedgerInk, fontSize = 24.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(8.dp))
        Text(
            "本轮共完成 ${summary.total} 个学习任务。",
            color = LedgerMuted,
            fontSize = 14.sp,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(24.dp))
        BlueActionButton(
            text = "返回词书",
            onClick = onExit,
            enabled = !busy,
            height = 48,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 26.dp),
        )
        if (canMarkPreviousWrong) {
            Spacer(Modifier.height(8.dp))
            TextButton(onClick = onCorrectPrevious, enabled = !busy) {
                Text("↶ 上一词改错", color = LedgerMuted, fontSize = 14.sp)
            }
        }
    }
}

@Composable
fun StudyActionButton(
    label: String,
    background: Color,
    foreground: Color,
    iconRes: Int,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    border: Boolean = false,
    height: Int = 52,
) {
    val shape = RoundedCornerShape(14.dp)
    Row(
        modifier = modifier
            .height(height.dp)
            .clip(shape)
            .background(if (enabled) background else background.copy(alpha = 0.42f))
            .then(if (border) Modifier.border(1.dp, LedgerLine, shape) else Modifier)
            .clickable(enabled = enabled, onClick = onClick)
            .semantics { contentDescription = label }
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        Icon(
            painter = painterResource(iconRes),
            contentDescription = null,
            tint = foreground.copy(alpha = if (enabled) 1f else 0.6f),
            modifier = Modifier.size(if (height >= 48) 20.dp else 17.dp),
        )
        Spacer(Modifier.width(if (height >= 48) 8.dp else 6.dp))
        Text(
            label,
            color = foreground.copy(alpha = if (enabled) 1f else 0.6f),
            fontSize = if (height >= 48) 17.sp else 14.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
        )
    }
}
