package app.lexledger.android

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private sealed interface SessionEntry {
    data class Chapter(val title: String, val beforePosition: Int) : SessionEntry
    data class Word(val row: SessionRow) : SessionEntry
}

private fun buildSessionEntries(rows: List<SessionRow>): List<SessionEntry> {
    val entries = ArrayList<SessionEntry>()
    var previousChapter: String? = null
    for (row in rows) {
        val chapter = row.word.chapter
        if (entries.isEmpty() || chapter != previousChapter) {
            entries += SessionEntry.Chapter(chapter.ifBlank { "未分组" }, row.position)
            previousChapter = chapter
        }
        entries += SessionEntry.Word(row)
    }
    return entries
}

@Composable
fun TabletRotateScreen() {
    Column(
        modifier = Modifier.fillMaxSize().background(LedgerPaper).padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_rotate_device),
            contentDescription = null,
            tint = Color.Unspecified,
            modifier = Modifier.size(66.dp),
        )
        Spacer(Modifier.height(18.dp))
        Text("请横屏使用", color = LedgerInk, fontSize = 26.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(10.dp))
        Text(
            "单词簿在平板上仅提供横屏页面。\n请将设备横过来，当前学习进度会保留。",
            color = LedgerMuted,
            fontSize = 15.sp,
            lineHeight = 24.sp,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
fun TabletApp(
    state: LedgerUiState,
    viewModel: LedgerViewModel,
    onMenu: () -> Unit,
    onPickFile: () -> Unit,
) {
    val book = state.activeBook
    if (book == null) {
        Column(Modifier.fillMaxSize().background(LedgerPaper).screenEnter()) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RoundIconButton(
                    iconRes = R.drawable.ic_menu,
                    description = "打开菜单",
                    onClick = onMenu,
                )
                Spacer(Modifier.width(8.dp))
                BrandMark()
            }
            HorizontalDivider(color = LedgerLine)
            EmptyLibrary(onPickFile)
        }
        return
    }

    val listState = rememberLazyListState()
    var studyMode by rememberSaveable { mutableStateOf(StudyMode.MAIN) }
    if (state.quick != null) {
        QuickBrowseScreen(book.name, state.quick, viewModel, tablet = true, bookId = book.id)
        return
    }
    val study = state.study
    val entries = remember(study?.id, state.sessionRows, state.fullStudyRows) {
        if (study != null) buildSessionEntries(state.sessionRows) else emptyList()
    }
    val activeSessionRow = if (study != null) {
        state.sessionRows.firstOrNull { it.state == "active" }
    } else null
    val activePosition = activeSessionRow?.position
    val pronounce = rememberPronunciation(
        viewModel,
        book.id,
        activeSessionRow?.word?.wordId,
        activeSessionRow?.taskId?.takeIf { it.isNotBlank() } ?: activePosition,
    )

    LaunchedEffect(study?.id, activePosition) {
        if (study == null || activePosition == null) return@LaunchedEffect
        val index = entries.indexOfFirst { it is SessionEntry.Word && it.row.position == activePosition }
        if (index >= 0) {
            withFrameNanos { }
            for (attempt in 0 until 5) {
                if (listState.layoutInfo.totalItemsCount > index) break
                withFrameNanos { }
            }
            val viewport = listState.layoutInfo.viewportEndOffset - listState.layoutInfo.viewportStartOffset
            val offset = if (viewport > 0) -(viewport * 0.56f).toInt() else 0
            listState.animateScrollToItem(index, offset)
        }
    }

    Column(Modifier.fillMaxSize().background(LedgerPaper).screenEnter()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RoundIconButton(
                iconRes = R.drawable.ic_menu,
                description = "打开菜单",
                onClick = onMenu,
            )
            Spacer(Modifier.width(6.dp))
            BrandMark(stacked = true)
            Spacer(Modifier.width(16.dp))
            Box(
                Modifier
                    .width(1.dp)
                    .height(34.dp)
                    .background(LedgerLine),
            )
            Spacer(Modifier.width(16.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    book.name,
                    color = LedgerInk,
                    fontSize = 21.sp,
                    lineHeight = 26.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    "${book.wordCount} 词 · ${state.plan.fresh} 未学",
                    color = LedgerMuted,
                    fontSize = 12.sp,
                )
            }
            Spacer(Modifier.width(16.dp))
            if (study != null) {
                BlueActionButton(
                    text = "退出背诵",
                    onClick = { viewModel.exitStudy() },
                    enabled = !state.studyBusy,
                    height = 44,
                )
            } else {
                StudyModeSwitch(
                    mode = studyMode,
                    plan = state.plan,
                    onModeChange = { studyMode = it },
                    modifier = Modifier.width(312.dp),
                )
                Spacer(Modifier.width(10.dp))
                BlueActionButton(
                    text = "开始背诵",
                    onClick = { viewModel.startStudy(studyMode, fullRows = true) },
                    enabled = state.canStartStudy(studyMode),
                    trailingArrow = true,
                    height = 44,
                )
            }
        }
        HorizontalDivider(color = LedgerLine)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(11.dp),
        ) {
            ChapterDropdown(
                chapters = book.chapters,
                selected = state.chapter,
                enabled = study == null && !state.studyBusy,
                onSelect = { viewModel.onChapterChange(it) },
                modifier = Modifier.width(204.dp),
            )
            val displayCount = if (study != null) study.total else state.rowsTotal
            if (study != null && study.mode == "shuffled") {
                Text(
                    "乱序背诵 · 剩余 ${study.remaining}",
                    color = LedgerBlueDark,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                )
            } else {
                Text("($displayCount 词)", color = LedgerMuted, fontSize = 12.sp)
            }
            FilterTabs(
                selected = state.filter,
                enabled = study == null && !state.studyBusy,
                onSelect = { viewModel.onFilterChange(it) },
                modifier = Modifier.width(236.dp),
            )
            Spacer(Modifier.weight(1f))
            LedgerSearchBox(
                value = state.query,
                enabled = study == null && !state.studyBusy,
                onChange = { viewModel.onQueryChange(it) },
                onSubmit = { viewModel.submitSearch() },
                modifier = Modifier.width(310.dp),
            )
        }
        HorizontalDivider(color = LedgerLine)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(LedgerHead)
                .padding(horizontal = 20.dp, vertical = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TableHeaderCell("序号", 0.55f)
            TableHeaderCell("单词与音标", 1.25f)
            TableHeaderCell("中文释义", 2.1f)
            TableHeaderCell("助记", 2.6f)
            TableHeaderCell("打卡历史", 1.15f)
            TableHeaderCell("操作", 0.95f)
        }
        Box(Modifier.fillMaxWidth().weight(1f)) {
            if (study != null) {
                if (state.sessionRows.isEmpty() && state.studyBusy) {
                    TableLoadingPlaceholder()
                } else {
                    LazyColumn(
                        state = listState,
                        modifier = Modifier.fillMaxSize(),
                    ) {
                        items(entries, key = { entry ->
                            when (entry) {
                                is SessionEntry.Chapter -> "chapter-${entry.beforePosition}"
                                is SessionEntry.Word -> "row-${entry.row.position}"
                            }
                        }) { entry ->
                            when (entry) {
                                is SessionEntry.Chapter -> ChapterBanner(entry.title)
                                is SessionEntry.Word -> {
                                    val row = entry.row
                                    val active = row.state == "active"
                                    val detailed = if (row.state == "answered") {
                                        null
                                    } else {
                                        state.revealedWords[row.word.wordId]
                                    }
                                    val detailKnown = row.word.meaning != null || detailed != null
                                    val shown = if (row.state == "answered") row.word else (detailed ?: row.word)
                                    TabletWordRow(
                                        word = shown,
                                        number = shown.number,
                                        active = active,
                                        detailKnown = detailKnown,
                                        answerState = row.state,
                                        answerOk = row.ok,
                                        practice = row.practice,
                                        onReveal = { viewModel.revealWord(row.word) },
                                        onSpeak = { pronounce(shown.wordId) },
                                        onEdit = { viewModel.beginEdit(shown) },
                                        onStar = { viewModel.toggleStar(shown) },
                                        onCut = { viewModel.toggleCut(shown) },
                                        modifier = Modifier.animateItem(),
                                    )
                                }
                            }
                        }
                    }
                }
            } else if (state.rows.isEmpty()) {
                Column(
                    modifier = Modifier.fillMaxSize().padding(28.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    Text(
                        if (state.query.isNotBlank()) "没有找到匹配的词条" else "这里还没有符合条件的词条",
                        color = LedgerInk,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 17.sp,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text("可以换一个筛选条件或搜索词。", color = LedgerMuted, fontSize = 13.sp)
                }
            } else {
                LazyColumn(
                    state = listState,
                    modifier = Modifier.fillMaxSize(),
                ) {
                    items(state.rows, key = { it.wordId }) { word ->
                        TabletWordRow(
                            word = word,
                            number = word.number,
                            active = false,
                            detailKnown = true,
                            answerState = "browse",
                            answerOk = null,
                            practice = false,
                            onReveal = {},
                            onEdit = { viewModel.beginEdit(word) },
                            onStar = { viewModel.toggleStar(word) },
                            onCut = { viewModel.toggleCut(word) },
                            modifier = Modifier.animateItem(),
                        )
                    }
                }
            }
            if (state.studyBusy) {
                androidx.compose.material3.LinearProgressIndicator(
                    modifier = Modifier.fillMaxWidth().align(Alignment.TopCenter),
                    color = LedgerBlue,
                )
            }
        }
        TabletBottomBar(
            state = state,
            viewModel = viewModel,
            activeDetail = activeSessionRow?.let { row -> state.revealedWords[row.word.wordId] ?: row.word },
        )
    }
}

@Composable
private fun RowScope.TableHeaderCell(text: String, weight: Float) {
    Text(
        text,
        modifier = Modifier.weight(weight).padding(end = 10.dp),
        color = LedgerMuted,
        fontSize = 12.sp,
        fontWeight = FontWeight.Medium,
        maxLines = 1,
    )
}

@Composable
private fun ChapterBanner(title: String) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(LedgerCanvas)
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier
                .width(3.dp)
                .height(15.dp)
                .clip(RoundedCornerShape(2.dp))
                .background(LedgerBlue),
        )
        Spacer(Modifier.width(8.dp))
        Text(title, color = LedgerInk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun TabletWordRow(
    word: WordItem,
    number: Int,
    active: Boolean,
    detailKnown: Boolean,
    answerState: String,
    answerOk: Boolean?,
    practice: Boolean,
    onReveal: () -> Unit,
    onEdit: () -> Unit,
    onStar: () -> Unit,
    onCut: () -> Unit,
    onSpeak: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val background by animateColorAsState(
        targetValue = if (active) LedgerBlueSoft else LedgerPaper,
        animationSpec = tween(260),
        label = "tabletRowBackground",
    )
    val barAlpha by animateFloatAsState(
        targetValue = if (active) 1f else 0f,
        animationSpec = tween(220),
        label = "tabletRowBar",
    )
    val numberColor by animateColorAsState(
        targetValue = if (active) LedgerBlueDark else LedgerMuted,
        animationSpec = tween(220),
        label = "tabletNumberColor",
    )
    val wordColor by animateColorAsState(
        targetValue = if (active) LedgerBlueDark else LedgerInk,
        animationSpec = tween(220),
        label = "tabletWordColor",
    )
    val starBorder by animateColorAsState(
        targetValue = if (word.star) LedgerGold.copy(alpha = 0.65f) else LedgerLine,
        animationSpec = tween(200),
        label = "tabletStarBorder",
    )
    val starBackground by animateColorAsState(
        targetValue = if (word.star) LedgerGoldSoft else LedgerPaper,
        animationSpec = tween(200),
        label = "tabletStarBackground",
    )
    val starTint by animateColorAsState(
        targetValue = if (word.star) LedgerGold else LedgerMuted,
        animationSpec = tween(180),
        label = "tabletStarTint",
    )
    val starPop by animateFloatAsState(
        targetValue = if (word.star) 1.14f else 1f,
        animationSpec = LedgerMotion.ToggleSpring,
        label = "tabletStarPop",
    )
    val barColor = LedgerBlue
    val dividerColor = LedgerLine
    Row(
        modifier = modifier
            .fillMaxWidth()
            .drawBehind {
                if (barAlpha > 0f) {
                    drawRect(
                        color = barColor.copy(alpha = barAlpha),
                        topLeft = Offset.Zero,
                        size = Size(3.dp.toPx(), size.height),
                    )
                }
                drawLine(
                    color = dividerColor,
                    start = Offset(0f, size.height),
                    end = Offset(size.width, size.height),
                    strokeWidth = 1.dp.toPx(),
                )
            }
            .background(background)
            .padding(start = 20.dp, end = 14.dp, top = 11.dp, bottom = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.weight(0.55f).padding(end = 8.dp)) {
            Text(
                number.toString(),
                color = numberColor,
                fontSize = 13.sp,
                fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
            )
        }
        Column(Modifier.weight(1.25f).padding(end = 12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    word.word,
                    color = wordColor,
                    fontFamily = FontFamily.Serif,
                    fontWeight = FontWeight.Bold,
                    fontSize = 20.sp,
                    lineHeight = 25.sp,
                    modifier = Modifier
                        .weight(1f, fill = false)
                        .then(onSpeak?.let { Modifier.clickable(onClickLabel = "播放发音", onClick = it) } ?: Modifier),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (practice) {
                    Spacer(Modifier.width(6.dp))
                    Text(
                        "重练",
                        color = LedgerBlue,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier
                            .clip(RoundedCornerShape(5.dp))
                            .background(LedgerBlueSoft)
                            .padding(horizontal = 5.dp, vertical = 2.dp),
                    )
                }
            }
            Spacer(Modifier.height(3.dp))
            Text(
                word.phoneticLine.ifBlank { "—" },
                color = if (word.phoneticLine.isBlank()) LedgerMuted else LedgerMuted,
                fontSize = 12.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Box(
            modifier = Modifier
                .weight(2.1f)
                .padding(end = 14.dp)
                .clickable {
                    if (detailKnown) onEdit() else onReveal()
                },
        ) {
            RevealSwap(
                revealed = detailKnown,
                label = "tabletMeaningReveal",
                placeholder = {
                    Text(
                        "轻触揭晓",
                        color = LedgerMuted,
                        fontSize = 13.sp,
                        modifier = Modifier
                            .clip(RoundedCornerShape(6.dp))
                            .background(LedgerHead)
                            .padding(horizontal = 8.dp, vertical = 3.dp),
                    )
                },
                content = {
                    val meaning = word.meaning?.takeIf { it.isNotBlank() }
                    Text(
                        meaning ?: "—",
                        color = if (meaning == null) LedgerMuted else LedgerInk,
                        fontSize = 14.sp,
                        lineHeight = 21.sp,
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
            )
        }
        Box(
            modifier = Modifier
                .weight(2.6f)
                .padding(end = 14.dp)
                .clickable {
                    if (detailKnown) onEdit() else onReveal()
                },
        ) {
            RevealSwap(
                revealed = detailKnown,
                label = "tabletNoteReveal",
                placeholder = {
                    Text(
                        "轻触揭晓助记",
                        color = LedgerMuted,
                        fontSize = 13.sp,
                    )
                },
                content = {
                    val note = word.note?.takeIf { it.isNotBlank() }
                    Text(
                        note ?: "写助记",
                        color = if (note == null) LedgerMuted else LedgerInk,
                        fontSize = 14.sp,
                        lineHeight = 21.sp,
                        fontStyle = if (note == null) androidx.compose.ui.text.font.FontStyle.Italic else androidx.compose.ui.text.font.FontStyle.Normal,
                        maxLines = 3,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
            )
        }
        Row(
            modifier = Modifier.weight(1.15f).padding(end = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val history = word.history
            val statusText = when {
                answerState == "active" -> "学习中"
                history.isEmpty() -> "未学习"
                else -> "已学 ${history.size} 次"
            }
            val statusColor by animateColorAsState(
                targetValue = when {
                    answerOk == false -> LedgerRed
                    answerOk == true -> LedgerGreen
                    active -> LedgerBlueDark
                    else -> LedgerMuted
                },
                animationSpec = tween(220),
                label = "tabletStatusColor",
            )
            Column {
                AnimatedContent(
                    targetState = statusText,
                    transitionSpec = {
                        (fadeIn(tween(180)) + slideInVertically(tween(200)) { it / 2 }) togetherWith
                            (fadeOut(tween(120)) + slideOutVertically(tween(140)) { -it / 2 }) using SizeTransform(clip = false)
                    },
                    label = "tabletStatusText",
                ) { text ->
                    Text(
                        text,
                        color = statusColor,
                        fontSize = 13.sp,
                        maxLines = 1,
                    )
                }
                if (history.isNotEmpty()) {
                    val wrong = history.count { !it.ok }
                    if (wrong > 0) {
                        Text("错 $wrong", color = LedgerRed.copy(alpha = 0.85f), fontSize = 11.sp)
                    }
                }
            }
            Spacer(Modifier.width(5.dp))
            Icon(
                painter = painterResource(R.drawable.ic_clock),
                contentDescription = null,
                tint = LedgerMuted,
                modifier = Modifier.size(15.dp),
            )
        }
        Row(
            modifier = Modifier.weight(0.95f),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            val starShape = RoundedCornerShape(9.dp)
            Box(
                modifier = Modifier
                    .size(34.dp)
                    .clip(starShape)
                    .border(1.dp, starBorder, starShape)
                    .background(starBackground)
                    .bouncyClickable(role = Role.Button, pressedScale = 0.9f, onClick = onStar)
                    .semantics { contentDescription = if (word.star) "取消星标" else "标星" },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painter = painterResource(if (word.star) R.drawable.ic_star_filled else R.drawable.ic_star_outline),
                    contentDescription = null,
                    tint = starTint,
                    modifier = Modifier
                        .size(18.dp)
                        .graphicsLayer {
                            scaleX = starPop
                            scaleY = starPop
                        },
                )
            }
            OutlinePillButton(
                text = if (word.cut) "已斩" else "斩",
                selected = word.cut,
                onClick = onCut,
                modifier = Modifier.width(44.dp),
                description = if (word.cut) "取消斩词" else "斩词",
            )
        }
    }
}

@Composable
private fun TabletBottomBar(
    state: LedgerUiState,
    viewModel: LedgerViewModel,
    activeDetail: WordItem?,
) {
    val study = state.study
    val pages = ((state.rowsTotal + LedgerViewModel.PAGE_SIZE - 1) / LedgerViewModel.PAGE_SIZE).coerceAtLeast(1)
    Surface(color = LedgerPaper) {
        Column {
            HorizontalDivider(color = LedgerLine)
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_edit),
                        contentDescription = null,
                        tint = LedgerMuted,
                        modifier = Modifier.size(15.dp),
                    )
                    Spacer(Modifier.width(6.dp))
                    Text(
                        if (study != null) "轻触行内释义或助记可编辑 · 本机自动保存" else "轻触释义或助记可直接编辑 · 本机已自动保存",
                        color = LedgerMuted,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                AnimatedVisibility(
                    visible = study != null && study.canMarkPreviousWrong,
                    enter = fadeIn(tween(180)) + scaleIn(tween(200), initialScale = 0.8f),
                    exit = fadeOut(tween(120)) + scaleOut(tween(130), targetScale = 0.9f),
                ) {
                    TextButton(
                        onClick = { viewModel.correctPrevious(true) },
                        enabled = !state.studyBusy,
                        contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp),
                    ) {
                        Text("↶ 改错", color = LedgerMuted, fontSize = 12.sp)
                    }
                }
                StudyActionButton(
                    label = "错误",
                    background = LedgerActionRed,
                    foreground = Color.White,
                    iconRes = R.drawable.ic_close,
                    enabled = study != null && study.remaining > 0 && activeDetail != null && !state.studyBusy,
                    onClick = { viewModel.answer(false, fullRows = true) },
                    modifier = Modifier.width(88.dp),
                    height = 40,
                )
                StudyActionButton(
                    label = "改写",
                    background = LedgerTan,
                    foreground = Color.White,
                    iconRes = R.drawable.ic_edit,
                    enabled = study != null && activeDetail != null && !state.studyBusy,
                    onClick = { activeDetail?.let { viewModel.beginEdit(it) } },
                    modifier = Modifier.width(88.dp),
                    height = 40,
                )
                StudyActionButton(
                    label = "正确",
                    background = LedgerActionGreen,
                    foreground = Color.White,
                    iconRes = R.drawable.ic_check,
                    enabled = study != null && study.remaining > 0 && activeDetail != null && !state.studyBusy,
                    onClick = { viewModel.answer(true, fullRows = true) },
                    modifier = Modifier.width(88.dp),
                    height = 40,
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    IconButton(
                        onClick = { viewModel.changePage(-1) },
                        enabled = study == null && state.page > 0 && !state.studyBusy,
                        modifier = Modifier.size(32.dp).semantics { contentDescription = "上一页" },
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_chevron_left),
                            contentDescription = null,
                            tint = if (study == null && state.page > 0) LedgerMuted else LedgerMuted.copy(alpha = 0.35f),
                            modifier = Modifier.size(20.dp),
                        )
                    }
                    AnimatedContent(
                        targetState = if (study != null) "1 / 1" else "${state.page + 1} / $pages",
                        transitionSpec = {
                            (fadeIn(tween(160)) + slideInHorizontally(tween(180)) { it / 3 }) togetherWith
                                (fadeOut(tween(110)) + slideOutHorizontally(tween(130)) { -it / 3 }) using SizeTransform(clip = false)
                        },
                        label = "tabletPageIndicator",
                    ) { label ->
                        Text(
                            label,
                            color = LedgerMuted,
                            fontSize = 13.sp,
                            modifier = Modifier.padding(horizontal = 2.dp),
                        )
                    }
                    IconButton(
                        onClick = { viewModel.changePage(1) },
                        enabled = study == null && state.page + 1 < pages && !state.studyBusy,
                        modifier = Modifier.size(32.dp).semantics { contentDescription = "下一页" },
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_chevron_right),
                            contentDescription = null,
                            tint = if (study == null && state.page + 1 < pages) LedgerMuted else LedgerMuted.copy(alpha = 0.35f),
                            modifier = Modifier.size(20.dp),
                        )
                    }
                }
            }
        }
    }
}
