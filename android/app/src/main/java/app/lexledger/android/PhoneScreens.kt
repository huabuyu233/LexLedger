package app.lexledger.android

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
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
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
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
    var studyMode by rememberSaveable { mutableStateOf(StudyMode.MAIN) }
    if (state.quick != null) {
        QuickBrowseScreen(state.activeBook?.name.orEmpty(), state.quick, viewModel, tablet = false, bookId = state.activeBook?.id.orEmpty())
    } else if (state.study != null) {
        PhoneStudyScreen(state, viewModel, onMenu, onPickFile)
    } else {
        PhoneLibraryScreen(
            state = state,
            viewModel = viewModel,
            onMenu = onMenu,
            onPickFile = onPickFile,
            studyMode = studyMode,
            onStudyModeChange = { studyMode = it },
        )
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
            .background(LedgerPaper)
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
    studyMode: StudyMode,
    onStudyModeChange: (StudyMode) -> Unit,
) {
    Column(Modifier.fillMaxSize().background(LedgerPaper).screenEnter()) {
        PhoneBrandBar(
            studying = false,
            actionLabel = if (state.activeBookId != null) "开始背诵" else null,
            actionEnabled = state.canStartStudy(studyMode),
            onMenu = onMenu,
            onAction = { viewModel.startStudy(studyMode, fullRows = false) },
        )
        AnimatedContent(
            targetState = state.activeBook,
            contentKey = { it?.id },
            transitionSpec = {
                (fadeIn(tween(260, easing = LedgerMotion.EnterEase)) +
                    slideInHorizontally(tween(300, easing = LedgerMotion.EnterEase)) { it / 14 }) togetherWith
                    (fadeOut(tween(150)) + slideOutHorizontally(tween(170)) { -it / 18 }) using SizeTransform(clip = false)
            },
            label = "phoneLibraryBook",
        ) { book ->
        if (book == null) {
            EmptyLibrary(onPickFile)
        } else {
            androidx.compose.foundation.layout.Column(Modifier.fillMaxSize()) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .background(LedgerPaper)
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
                    "${book.wordCount} 词 · ${state.plan.fresh} 未学",
                    color = LedgerMuted,
                    fontSize = 13.sp,
                )
                Spacer(Modifier.height(10.dp))
                StudyModeSwitch(
                    mode = studyMode,
                    plan = state.plan,
                    onModeChange = onStudyModeChange,
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(10.dp))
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
                                modifier = Modifier.animateItem(),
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
    }
}

@Composable
private fun PhoneLibraryWordCard(
    word: WordItem,
    onEdit: () -> Unit,
    onStar: () -> Unit,
    onCut: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(16.dp)
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .background(LedgerPaper)
            .border(1.dp, LedgerLine, shape)
            .bouncyClickable(pressedScale = 0.985f, onClick = onEdit)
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
    val borderColor by animateColorAsState(
        targetValue = if (starred) LedgerGold.copy(alpha = 0.7f) else LedgerLine,
        animationSpec = tween(200),
        label = "starBorder",
    )
    val background by animateColorAsState(
        targetValue = if (starred) LedgerGoldSoft else LedgerPaper,
        animationSpec = tween(200),
        label = "starBackground",
    )
    val tint by animateColorAsState(
        targetValue = if (starred) LedgerGold else LedgerMuted,
        animationSpec = tween(180),
        label = "starTint",
    )
    val pop by animateFloatAsState(
        targetValue = if (starred) 1.14f else 1f,
        animationSpec = LedgerMotion.ToggleSpring,
        label = "starPop",
    )
    val tilt by animateFloatAsState(
        targetValue = if (starred) 10f else 0f,
        animationSpec = LedgerMotion.ToggleSpring,
        label = "starTilt",
    )
    Box(
        modifier = modifier
            .size(size.dp)
            .clip(CircleShape)
            .border(1.dp, borderColor, CircleShape)
            .background(background)
            .bouncyClickable(role = Role.Button, pressedScale = 0.9f, onClick = onClick)
            .semantics { contentDescription = if (starred) "取消星标" else "标星" },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painter = painterResource(if (starred) R.drawable.ic_star_filled else R.drawable.ic_star_outline),
            contentDescription = null,
            tint = tint,
            modifier = Modifier
                .size((size * 0.52f).dp)
                .graphicsLayer {
                    scaleX = pop
                    scaleY = pop
                    rotationZ = tilt
                },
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
    val borderColor by animateColorAsState(
        targetValue = if (cut) LedgerBlue.copy(alpha = 0.65f) else LedgerLine,
        animationSpec = tween(200),
        label = "cutBorder",
    )
    val background by animateColorAsState(
        targetValue = if (cut) LedgerBlueSoft else LedgerPaper,
        animationSpec = tween(200),
        label = "cutBackground",
    )
    val contentColor by animateColorAsState(
        targetValue = if (cut) LedgerBlueDark else LedgerMuted,
        animationSpec = tween(180),
        label = "cutContent",
    )
    Row(
        modifier = modifier
            .height(if (compact) 36.dp else 35.dp)
            .clip(shape)
            .border(1.dp, borderColor, shape)
            .background(background)
            .bouncyClickable(role = Role.Button, pressedScale = 0.94f, onClick = onClick)
            .semantics { contentDescription = if (cut) "取消斩词" else "斩词" }
            .padding(horizontal = if (compact) 8.dp else 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_cut),
            contentDescription = null,
            tint = contentColor,
            modifier = Modifier.size(if (compact) 14.dp else 16.dp),
        )
        AnimatedContent(
            targetState = cut,
            transitionSpec = {
                (fadeIn(tween(160)) + slideInVertically(tween(180)) { it / 2 }) togetherWith
                    (fadeOut(tween(110)) + slideOutVertically(tween(130)) { -it / 2 }) using SizeTransform(clip = false)
            },
            label = "cutLabel",
        ) { isCut ->
            Text(
                if (isCut) "已斩" else "斩",
                color = contentColor,
                fontSize = 13.sp,
                fontWeight = if (isCut) FontWeight.SemiBold else FontWeight.Normal,
                maxLines = 1,
            )
        }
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

private data class PhoneCardSnapshot(
    val word: WordItem,
    val revealed: Boolean,
    val canReveal: Boolean,
    val cardKey: String,
    val timelineIndex: Int,
)

@Composable
private fun PhoneStudyScreen(
    state: LedgerUiState,
    viewModel: LedgerViewModel,
    onMenu: () -> Unit,
    onPickFile: () -> Unit,
) {
    val summary = state.study ?: return
    val row = state.activeRow
    val pending = state.pendingAnswer
    val reviewing = state.reviewedRow
    val detail = when {
        reviewing != null -> state.revealedWords[reviewing.word.wordId] ?: reviewing.word
        pending != null -> pending.word
        else -> row?.let { state.revealedWords[it.word.wordId] ?: it.word }
    }
    val revealed = reviewing != null || pending != null ||
        (row != null && (state.revealedWords.containsKey(row.word.wordId) || row.word.meaning != null))
    val completed = reviewing == null && pending == null && summary.remaining == 0
    val timelineIndex = when {
        reviewing != null -> reviewing.position
        pending != null -> summary.completed - 1
        else -> summary.completed
    }
    val snapshot = detail?.let {
        PhoneCardSnapshot(
            word = it,
            revealed = revealed,
            canReveal = reviewing == null && !revealed && row != null && !state.studyBusy,
            cardKey = reviewing?.taskId ?: pending?.taskId ?: row?.taskId ?: it.wordId,
            timelineIndex = timelineIndex,
        )
    }
    val pronounce = rememberPronunciation(
        viewModel,
        state.activeBook?.id.orEmpty(),
        detail?.wordId,
        snapshot?.cardKey,
    )
    val density = LocalDensity.current
    val swipeThreshold = with(density) { 64.dp.toPx() }
    var dragOffset by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(snapshot?.cardKey, reviewing?.position, pending?.taskId, completed) {
        dragOffset = 0f
    }
    val progressTarget = if (summary.total > 0) {
        (summary.completed.toFloat() / summary.total).coerceIn(0f, 1f)
    } else 0f
    val progress by animateFloatAsState(
        targetValue = progressTarget,
        animationSpec = tween(360, easing = LedgerMotion.EnterEase),
        label = "studyProgress",
    )
    Column(Modifier.fillMaxSize().background(LedgerPaper).screenEnter()) {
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
                .background(LedgerPaper)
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
            val modeLabel = if (summary.mode == "shuffled") "乱序背诵" else "到期复习"
            val chapterLabel = detail?.chapter?.takeIf { it.isNotBlank() } ?: "全部章节"
            AnimatedContent(
                targetState = summary.remaining,
                transitionSpec = {
                    (fadeIn(tween(200)) + slideInVertically(tween(240, easing = LedgerMotion.EnterEase)) { it / 2 }) togetherWith
                        (fadeOut(tween(130)) + slideOutVertically(tween(150)) { -it / 2 })
                },
                label = "remainingCount",
            ) { remaining ->
                Text(
                    if (summary.mode == "shuffled") "$modeLabel · 剩余 $remaining"
                    else "$modeLabel · 剩余 $remaining · $chapterLabel",
                    color = LedgerMuted,
                    fontSize = 14.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(Modifier.height(12.dp))
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(6.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(LedgerLine),
            ) {
                if (progress > 0f) {
                    Box(
                        Modifier
                            .fillMaxWidth(progress)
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
                .background(LedgerCanvas)
                .graphicsLayer { translationX = dragOffset }
                .pointerInput(state.study?.id, state.studyBusy, snapshot?.cardKey, reviewing?.position, completed) {
                    detectHorizontalDragGestures(
                        onDragStart = { dragOffset = 0f },
                        onHorizontalDrag = { change, dragAmount ->
                            change.consume()
                            dragOffset = (dragOffset + dragAmount * 0.92f)
                                .coerceIn(-swipeThreshold * 2.2f, swipeThreshold * 2.2f)
                        },
                        onDragEnd = {
                            val dx = dragOffset
                            dragOffset = 0f
                            if (!state.studyBusy) {
                                if (dx <= -swipeThreshold) {
                                    viewModel.previousReviewedPhoneWord()
                                } else if (dx >= swipeThreshold && reviewing != null) {
                                    viewModel.nextReviewedPhoneWord()
                                }
                            }
                        },
                        onDragCancel = { dragOffset = 0f },
                    )
                },
        ) {
            when {
                completed -> {
                    PhoneCompletion(
                        summary = summary,
                        busy = state.studyBusy,
                        onExit = { viewModel.exitStudy() },
                    )
                }
                snapshot != null -> {
                    AnimatedContent(
                        targetState = snapshot,
                        contentKey = { it.cardKey },
                        transitionSpec = {
                            val direction = if (targetState.timelineIndex >= initialState.timelineIndex) 1 else -1
                            (
                                fadeIn(tween(240, easing = LedgerMotion.EnterEase)) +
                                    slideInHorizontally(tween(310, easing = LedgerMotion.EnterEase)) { it / 12 * direction }
                                ) togetherWith (
                                fadeOut(tween(150)) +
                                    slideOutHorizontally(tween(180)) { -it / 18 * direction }
                                ) using SizeTransform(clip = false)
                        },
                        label = "phoneStudyWord",
                    ) { card ->
                        PhoneStudyCard(
                            word = card.word,
                            revealed = card.revealed,
                            canReveal = card.canReveal,
                            busy = state.studyBusy,
                            onReveal = { viewModel.revealWord(card.word) },
                            onSpeak = { pronounce(card.word.wordId) },
                            onEdit = { viewModel.beginEdit(card.word) },
                            onStar = { viewModel.toggleStar(card.word) },
                            onCut = { viewModel.toggleCut(card.word) },
                        )
                    }
                }
                else -> {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        LinearProgressIndicator(color = LedgerBlue)
                    }
                }
            }
            androidx.compose.animation.AnimatedVisibility(
                visible = state.studyBusy,
                enter = fadeIn(tween(150)),
                exit = fadeOut(tween(200)),
                modifier = Modifier.align(Alignment.TopCenter),
            ) {
                LinearProgressIndicator(
                    modifier = Modifier.fillMaxWidth(),
                    color = LedgerBlue,
                )
            }
        }
        if (summary.remaining > 0 || pending != null || reviewing != null) {
            Surface(color = LedgerPaper) {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                ) {
                    HorizontalDivider(color = LedgerLine)
                    Spacer(Modifier.height(8.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        val leftMarksWrong = if (reviewing != null) reviewing.ok == true else pending?.ok != false
                        val leftLabel = when {
                            reviewing != null -> if (reviewing.ok == true) "改错" else "改对"
                            leftMarksWrong -> "错误"
                            else -> "改对"
                        }
                        val leftEnabled = if (reviewing != null) {
                            reviewing.canCorrect && !state.studyBusy
                        } else {
                            (if (pending == null) row != null else pending.canCorrect) && !state.studyBusy
                        }
                        StudyActionButton(
                            label = leftLabel,
                            background = if (leftMarksWrong) LedgerActionRed else LedgerActionGreen,
                            foreground = Color.White,
                            iconRes = if (leftMarksWrong) R.drawable.ic_close else R.drawable.ic_check,
                            enabled = leftEnabled,
                            onClick = {
                                when {
                                    reviewing != null -> viewModel.correctReviewedPhoneWord()
                                    pending == null -> viewModel.answerPhone(false)
                                    else -> viewModel.changePendingPhoneAnswer()
                                }
                            },
                            modifier = Modifier.weight(1f),
                        )
                        StudyActionButton(
                            label = if (reviewing != null) "下一词" else if (pending == null) "正确" else "下一词",
                            background = if (reviewing == null && pending == null) LedgerActionGreen else LedgerActionBlue,
                            foreground = Color.White,
                            iconRes = if (reviewing == null && pending == null) R.drawable.ic_check else R.drawable.ic_chevron_right,
                            enabled = if (reviewing != null) {
                                !state.studyBusy
                            } else if (pending == null) {
                                row != null && !state.studyBusy
                            } else {
                                !state.studyBusy
                            },
                            onClick = {
                                when {
                                    reviewing != null -> viewModel.nextReviewedPhoneWord()
                                    pending == null -> viewModel.answerPhone(true)
                                    else -> viewModel.nextPhoneWord()
                                }
                            },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun PhoneStudyCard(
    word: WordItem,
    revealed: Boolean,
    canReveal: Boolean,
    busy: Boolean,
    onReveal: () -> Unit,
    onSpeak: () -> Unit,
    onEdit: () -> Unit,
    onStar: () -> Unit,
    onCut: () -> Unit,
) {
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
                .animateContentSize(animationSpec = LedgerMotion.LayoutSpring)
                .clip(shape)
                .background(LedgerPaper)
                .border(1.dp, LedgerLine, shape)
                .clickable(enabled = canReveal, onClick = onReveal)
                .padding(horizontal = 18.dp, vertical = 16.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("#${word.number}", color = LedgerMuted, fontSize = 14.sp)
                Spacer(Modifier.width(8.dp))
                val status = when {
                    word.cut -> "已斩"
                    word.history.isEmpty() -> "未学习"
                    else -> "复习中"
                }
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(8.dp))
                        .background(LedgerHead)
                        .padding(horizontal = 9.dp, vertical = 5.dp),
                ) {
                    Text(status, color = LedgerInk, fontSize = 13.sp)
                }
                Spacer(Modifier.weight(1f))
                StarCircleButton(
                    starred = word.star,
                    onClick = onStar,
                    size = 37,
                )
                Spacer(Modifier.width(8.dp))
                CutPillButton(
                    cut = word.cut,
                    onClick = onCut,
                )
            }
            Spacer(Modifier.height(16.dp))
            Text(
                word.word,
                color = LedgerBlueDark,
                fontFamily = FontFamily.Serif,
                fontWeight = FontWeight.Bold,
                fontSize = 36.sp,
                lineHeight = 42.sp,
                letterSpacing = (-0.4).sp,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.clickable(onClickLabel = "播放发音", onClick = onSpeak),
            )
            if (word.phoneticLine.isNotBlank()) {
                Spacer(Modifier.height(10.dp))
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(20.dp))
                        .background(LedgerBlueSoft)
                        .padding(horizontal = 13.dp, vertical = 7.dp),
                ) {
                    Text(
                        word.phoneticLine,
                        color = LedgerBlueDark,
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
            RevealSwap(
                revealed = revealed,
                label = "phoneMeaningReveal",
                placeholder = {
                    Column {
                        MaskedBar(Modifier.fillMaxWidth())
                        Spacer(Modifier.height(8.dp))
                        MaskedBar(Modifier.fillMaxWidth(0.82f))
                    }
                },
                content = {
                    Text(
                        word.meaning?.takeIf { it.isNotBlank() } ?: "暂无释义",
                        color = if (word.meaning.isNullOrBlank()) LedgerMuted else LedgerInk,
                        fontSize = 18.sp,
                        lineHeight = 28.sp,
                    )
                },
            )
            Spacer(Modifier.height(18.dp))
            HorizontalDivider(color = LedgerLine)
            Spacer(Modifier.height(18.dp))
            Text("助记", color = LedgerMuted, fontSize = 14.sp)
            Spacer(Modifier.height(11.dp))
            RevealSwap(
                revealed = revealed,
                label = "phoneNoteReveal",
                placeholder = {
                    Column {
                        MaskedBar(Modifier.fillMaxWidth())
                        Spacer(Modifier.height(8.dp))
                        MaskedBar(Modifier.fillMaxWidth(0.9f))
                    }
                },
                content = {
                    Text(
                        word.note?.takeIf { it.isNotBlank() } ?: "还没有助记，点击「改写」添加。",
                        color = if (word.note.isNullOrBlank()) LedgerMuted else LedgerInk,
                        fontSize = 16.sp,
                        lineHeight = 25.sp,
                        fontWeight = if (word.note.isNullOrBlank()) FontWeight.Normal else FontWeight.Medium,
                    )
                },
            )
            Spacer(Modifier.height(20.dp))
            RevealSwap(
                revealed = revealed,
                label = "phoneRevealFooter",
                placeholder = {
                    Text(
                        "轻触遮罩或点击下方按钮揭晓",
                        color = LedgerMuted,
                        fontSize = 13.sp,
                        modifier = Modifier.fillMaxWidth(),
                        textAlign = TextAlign.Center,
                    )
                },
                content = {
                    Column(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Text(
                            "已揭晓",
                            color = LedgerMuted,
                            fontSize = 13.sp,
                            textAlign = TextAlign.Center,
                        )
                        TextButton(
                            onClick = onEdit,
                            enabled = !busy,
                        ) {
                            Text("改写释义 / 助记", color = LedgerBlueDark, fontSize = 13.sp)
                        }
                    }
                },
            )
        }
    }
}

@Composable
private fun PhoneCompletion(
    summary: StudySummary,
    busy: Boolean,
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
    val background by animateColorAsState(
        targetValue = if (enabled) background else background.copy(alpha = 0.42f),
        animationSpec = tween(220),
        label = "actionBackground",
    )
    val contentColor by animateColorAsState(
        targetValue = if (enabled) foreground else foreground.copy(alpha = 0.6f),
        animationSpec = tween(180),
        label = "actionForeground",
    )
    Row(
        modifier = modifier
            .height(height.dp)
            .clip(shape)
            .background(background)
            .then(if (border) Modifier.border(1.dp, LedgerLine, shape) else Modifier)
            .bouncyClickable(enabled = enabled, role = Role.Button, pressedScale = 0.955f, onClick = onClick)
            .semantics { contentDescription = label }
            .padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        AnimatedContent(
            targetState = iconRes,
            transitionSpec = {
                (fadeIn(tween(180)) + scaleIn(tween(200), initialScale = 0.6f)) togetherWith
                    (fadeOut(tween(120)) + scaleOut(tween(130), targetScale = 0.6f))
            },
            label = "actionIcon",
        ) { icon ->
            Icon(
                painter = painterResource(icon),
                contentDescription = null,
                tint = contentColor,
                modifier = Modifier.size(if (height >= 48) 20.dp else 17.dp),
            )
        }
        Spacer(Modifier.width(if (height >= 48) 8.dp else 6.dp))
        AnimatedContent(
            targetState = label,
            transitionSpec = {
                (fadeIn(tween(180)) + slideInVertically(tween(210)) { it / 2 }) togetherWith
                    (fadeOut(tween(120)) + slideOutVertically(tween(140)) { -it / 2 }) using SizeTransform(clip = false)
            },
            label = "actionLabel",
        ) { text ->
            Text(
                text,
                color = contentColor,
                fontSize = if (height >= 48) 17.sp else 14.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
            )
        }
    }
}
