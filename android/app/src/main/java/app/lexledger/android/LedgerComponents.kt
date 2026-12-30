package app.lexledger.android

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

@Composable
fun BrandMark(
    stacked: Boolean = false,
    compact: Boolean = false,
    modifier: Modifier = Modifier,
) {
    Row(modifier = modifier, verticalAlignment = Alignment.CenterVertically) {
        Icon(
            painter = painterResource(R.drawable.ic_book_logo),
            contentDescription = null,
            tint = Color.Unspecified,
            modifier = Modifier.size(if (compact) 24.dp else 28.dp),
        )
        Spacer(Modifier.width(if (compact) 7.dp else 9.dp))
        if (stacked) {
            Column(verticalArrangement = Arrangement.spacedBy(0.dp)) {
                Text(
                    "单词簿",
                    color = LedgerInk,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.Bold,
                    lineHeight = 20.sp,
                )
                Text(
                    "LexLedger",
                    color = LedgerMuted,
                    fontSize = 12.sp,
                    lineHeight = 15.sp,
                )
            }
        } else {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "单词簿",
                    color = LedgerInk,
                    fontSize = if (compact) 16.sp else 18.sp,
                    fontWeight = FontWeight.Bold,
                )
                Spacer(Modifier.width(7.dp))
                Text(
                    "LexLedger",
                    color = LedgerMuted,
                    fontSize = if (compact) 12.sp else 13.sp,
                )
            }
        }
    }
}

@Composable
fun RoundIconButton(
    iconRes: Int,
    description: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tint: Color = LedgerInk,
    enabled: Boolean = true,
) {
    val interaction = remember { MutableInteractionSource() }
    val scale = rememberPressScale(interaction, enabled)
    IconButton(
        onClick = onClick,
        enabled = enabled,
        interactionSource = interaction,
        modifier = modifier
            .size(42.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .semantics { contentDescription = description },
    ) {
        Icon(
            painter = painterResource(iconRes),
            contentDescription = null,
            tint = if (enabled) tint else tint.copy(alpha = 0.35f),
            modifier = Modifier.size(24.dp),
        )
    }
}

@Composable
fun BlueActionButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    trailingArrow: Boolean = false,
    height: Int = 44,
) {
    val interaction = remember { MutableInteractionSource() }
    val scale = rememberPressScale(interaction, enabled)
    Button(
        onClick = onClick,
        enabled = enabled,
        interactionSource = interaction,
        modifier = modifier
            .height(height.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            },
        shape = RoundedCornerShape(12.dp),
        contentPadding = PaddingValues(horizontal = 18.dp, vertical = 0.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = LedgerBlue,
            contentColor = LedgerOnBlue,
            disabledContainerColor = LedgerBlue.copy(alpha = 0.35f),
            disabledContentColor = LedgerOnBlue.copy(alpha = 0.8f),
        ),
    ) {
        Text(text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        if (trailingArrow) {
            Spacer(Modifier.width(6.dp))
            Icon(
                painter = painterResource(R.drawable.ic_chevron_right),
                contentDescription = null,
                modifier = Modifier.size(18.dp),
            )
        }
    }
}

@Composable
fun StudyModeSwitch(
    mode: StudyMode,
    plan: PlanStats,
    onModeChange: (StudyMode) -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(12.dp)
    BoxWithConstraints(
        modifier = modifier
            .height(44.dp)
            .clip(shape)
            .background(LedgerHead)
            .border(1.dp, LedgerLine, shape)
            .padding(3.dp),
    ) {
        val slotWidth = maxWidth / StudyMode.entries.size
        val indicatorOffset by animateDpAsState(
            targetValue = slotWidth * mode.ordinal,
            animationSpec = tween(260, easing = LedgerMotion.EnterEase),
            label = "studyModeIndicator",
        )
        Box(
            modifier = Modifier
                .offset(x = indicatorOffset)
                .width(slotWidth)
                .fillMaxHeight()
                .shadow(1.5.dp, RoundedCornerShape(9.dp), clip = false)
                .clip(RoundedCornerShape(9.dp))
                .background(LedgerPaper),
        )
        Row(modifier = Modifier.fillMaxSize().selectableGroup()) {
            StudyMode.entries.forEach { option ->
                StudyModeOption(
                    label = option.label,
                    subtitle = when (option) {
                        StudyMode.MAIN -> "${plan.due + plan.practice} 待复习"
                        StudyMode.SHUFFLED -> "${plan.shuffledDue + plan.shuffledPractice} 待复习"
                        StudyMode.QUICK -> "不计复习"
                    },
                    selected = mode == option,
                    modifier = Modifier.weight(1f),
                    onClick = { if (mode != option) onModeChange(option) },
                )
            }
        }
    }
}

@Composable
private fun StudyModeOption(
    label: String,
    subtitle: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val labelColor by animateColorAsState(
        targetValue = if (selected) LedgerBlueDark else LedgerMuted,
        animationSpec = tween(200),
        label = "studyModeLabel",
    )
    val subtitleColor by animateColorAsState(
        targetValue = if (selected) LedgerBlue else LedgerMuted,
        animationSpec = tween(200),
        label = "studyModeSubtitle",
    )
    Column(
        modifier = modifier
            .fillMaxHeight()
            .clip(RoundedCornerShape(9.dp))
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .semantics { contentDescription = "$label，$subtitle" }
            .padding(horizontal = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = label,
            color = labelColor,
            fontSize = 13.sp,
            lineHeight = 15.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
        )
        Text(
            text = subtitle,
            color = subtitleColor,
            fontSize = 10.sp,
            lineHeight = 12.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
    }
}

@Composable
fun FilterTabs(
    selected: WordFilter,
    enabled: Boolean,
    onSelect: (WordFilter) -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(10.dp)
    val activeFill = LedgerBlue
    val entries = WordFilter.entries
    val targetIndex = entries.indexOf(selected).coerceAtLeast(0).toFloat()
    val indicator by animateFloatAsState(
        targetValue = targetIndex,
        animationSpec = tween(240, easing = LedgerMotion.EnterEase),
        label = "filterIndicator",
    )
    Box(
        modifier = modifier
            .height(38.dp)
            .clip(shape)
            .border(1.dp, LedgerLine, shape)
            .background(LedgerPaper)
            .drawBehind {
                val slot = size.width / entries.size
                val inset = 2.dp.toPx()
                drawRoundRect(
                    color = activeFill,
                    topLeft = Offset(slot * indicator + inset, inset),
                    size = Size(slot - inset * 2, size.height - inset * 2),
                    cornerRadius = CornerRadius(8.dp.toPx()),
                )
            },
    ) {
        Row(Modifier.fillMaxSize()) {
            entries.forEach { item ->
                val active = item == selected
                val labelColor by animateColorAsState(
                    targetValue = when {
                        active -> LedgerOnBlue
                        enabled -> LedgerInk
                        else -> LedgerMuted.copy(alpha = 0.55f)
                    },
                    animationSpec = tween(180),
                    label = "filterLabel",
                )
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .clickable(enabled = enabled && !active) { onSelect(item) }
                        .semantics {
                            role = Role.Tab
                            contentDescription = "筛选${item.label}"
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        item.label,
                        color = labelColor,
                        fontSize = 13.sp,
                        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

@Composable
fun ChapterDropdown(
    chapters: List<String>,
    selected: String?,
    enabled: Boolean,
    onSelect: (String?) -> Unit,
    modifier: Modifier = Modifier,
) {
    var expanded by remember { mutableStateOf(false) }
    val interaction = remember { MutableInteractionSource() }
    val scale = rememberPressScale(interaction, enabled)
    val chevron by animateFloatAsState(
        targetValue = if (expanded) 180f else 0f,
        animationSpec = tween(200, easing = LedgerMotion.StandardEase),
        label = "chapterChevron",
    )
    Box(modifier = modifier) {
        OutlinedButton(
            onClick = { expanded = true },
            enabled = enabled,
            interactionSource = interaction,
            modifier = Modifier
                .fillMaxWidth()
                .height(40.dp)
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                },
            shape = RoundedCornerShape(10.dp),
            border = BorderStroke(1.dp, LedgerLine),
            contentPadding = PaddingValues(start = 13.dp, end = 9.dp),
            colors = ButtonDefaults.outlinedButtonColors(
                contentColor = LedgerInk,
                disabledContentColor = LedgerMuted.copy(alpha = 0.6f),
            ),
        ) {
            Text(
                selected?.takeIf { it.isNotBlank() } ?: "全部章节",
                modifier = Modifier.weight(1f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                fontSize = 13.sp,
            )
            Icon(
                painter = painterResource(R.drawable.ic_chevron_down),
                contentDescription = null,
                modifier = Modifier
                    .size(18.dp)
                    .rotate(chevron),
            )
        }
        DropdownMenu(
            expanded = expanded,
            onDismissRequest = { expanded = false },
            modifier = Modifier.heightIn(max = 340.dp),
        ) {
            DropdownMenuItem(
                text = { Text("全部章节") },
                onClick = {
                    expanded = false
                    onSelect(null)
                },
            )
            chapters.forEach { chapter ->
                DropdownMenuItem(
                    text = { Text(chapter.ifBlank { "未分组" }) },
                    onClick = {
                        expanded = false
                        onSelect(chapter)
                    },
                )
            }
        }
    }
}

@Composable
fun LedgerSearchBox(
    value: String,
    enabled: Boolean,
    onChange: (String) -> Unit,
    onSubmit: () -> Unit,
    modifier: Modifier = Modifier,
    placeholder: String = "搜索本单元单词、释义或助记",
) {
    var focused by remember { mutableStateOf(false) }
    val borderColor by animateColorAsState(
        targetValue = if (focused) LedgerBlue else LedgerLine,
        animationSpec = tween(180),
        label = "searchBorder",
    )
    val iconTint by animateColorAsState(
        targetValue = if (focused) LedgerBlue else LedgerMuted,
        animationSpec = tween(180),
        label = "searchIcon",
    )
    BasicTextField(
        value = value,
        onValueChange = onChange,
        enabled = enabled,
        singleLine = true,
        textStyle = TextStyle(color = LedgerInk, fontSize = 14.sp),
        cursorBrush = SolidColor(LedgerBlue),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { onSubmit() }),
        modifier = modifier
            .height(40.dp)
            .onFocusChanged { focused = it.isFocused },
        decorationBox = { innerTextField ->
            val shape = RoundedCornerShape(10.dp)
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .clip(shape)
                    .border(1.dp, borderColor, shape)
                    .background(LedgerPaper)
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_search),
                    contentDescription = null,
                    tint = if (enabled) iconTint else LedgerMuted.copy(alpha = 0.5f),
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(8.dp))
                Box(Modifier.weight(1f)) {
                    if (value.isEmpty()) {
                        Text(
                            placeholder,
                            color = if (enabled) LedgerMuted else LedgerMuted,
                            fontSize = 13.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    innerTextField()
                }
                AnimatedVisibility(
                    visible = value.isNotEmpty() && enabled,
                    enter = fadeIn(tween(150)) + scaleIn(tween(170), initialScale = 0.7f),
                    exit = fadeOut(tween(90)) + scaleOut(tween(120), targetScale = 0.7f),
                ) {
                    IconButton(
                        onClick = { onChange("") },
                        modifier = Modifier.size(26.dp),
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_close),
                            contentDescription = "清除搜索",
                            tint = LedgerMuted,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
            }
        },
    )
}

@Composable
fun MaskedBar(modifier: Modifier = Modifier, alpha: Float = 1f) {
    Box(
        modifier = modifier
            .height(16.dp)
            .clip(RoundedCornerShape(8.dp))
            .background(LedgerLine.copy(alpha = alpha)),
    )
}

@Composable
fun OutlinePillButton(
    text: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    description: String = text,
) {
    val shape = RoundedCornerShape(10.dp)
    Box(
        modifier = modifier
            .height(34.dp)
            .clip(shape)
            .border(1.dp, if (selected) LedgerBlue.copy(alpha = 0.65f) else LedgerLine, shape)
            .background(if (selected) LedgerBlueSoft else LedgerPaper)
            .clickable(onClick = onClick)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            color = if (selected) LedgerBlueDark else LedgerMuted,
            fontSize = 13.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            maxLines = 1,
        )
    }
}

@Composable
fun StatusNotice(text: String, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier
            .padding(horizontal = 18.dp, vertical = 14.dp)
            .widthIn(max = 520.dp),
        shape = RoundedCornerShape(14.dp),
        color = LedgerBlueSoft,
        border = BorderStroke(1.dp, LedgerLine),
        shadowElevation = 4.dp,
    ) {
        Row(
            modifier = Modifier.padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text,
                color = LedgerInk,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = onDismiss, modifier = Modifier.size(36.dp)) {
                Icon(
                    painter = painterResource(R.drawable.ic_close),
                    contentDescription = "关闭提示",
                    tint = LedgerMuted,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
    }
}

@Composable
fun ErrorNotice(text: String, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier
            .padding(horizontal = 18.dp, vertical = 14.dp)
            .widthIn(max = 560.dp),
        shape = RoundedCornerShape(14.dp),
        color = LedgerErrorSoft,
        border = BorderStroke(1.dp, LedgerErrorSoft),
        shadowElevation = 4.dp,
    ) {
        Row(
            modifier = Modifier.padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text,
                color = LedgerOnErrorSoft,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.weight(1f),
            )
            IconButton(onClick = onDismiss, modifier = Modifier.size(36.dp)) {
                Icon(
                    painter = painterResource(R.drawable.ic_close),
                    contentDescription = "关闭错误提示",
                    tint = LedgerOnErrorSoft,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
    }
}

@Composable
fun ImportPreviewDialog(
    preview: DraftPreview,
    defaultName: String,
    busy: Boolean,
    error: String?,
    onConfirm: (String, Boolean) -> Unit,
    onCancel: () -> Unit,
) {
    var name by rememberSaveable(preview.draftId) { mutableStateOf(preview.name ?: defaultName) }
    var includeAnki by rememberSaveable(preview.draftId) { mutableStateOf(preview.logs > 0) }
    Dialog(
        onDismissRequest = { if (!busy) onCancel() },
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        AnimatedDialogSurface(
            modifier = Modifier
                .padding(20.dp)
                .widthIn(max = 480.dp)
                .fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier
                    .verticalScroll(rememberScrollState())
                    .padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("导入词书", style = MaterialTheme.typography.titleLarge, color = LedgerInk)
                        Text(
                            "导入会新建一本词书，不会覆盖已有词书。",
                            style = MaterialTheme.typography.bodySmall,
                            color = LedgerMuted,
                        )
                    }
                    IconButton(onClick = { if (!busy) onCancel() }, enabled = !busy) {
                        Icon(
                            painter = painterResource(R.drawable.ic_close),
                            contentDescription = "取消导入",
                            tint = LedgerMuted,
                        )
                    }
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(LedgerCartColor)
                        .padding(12.dp),
                    horizontalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    ImportStat("词条", preview.total)
                    if (preview.merged > 0) ImportStat("合并", preview.merged)
                    if (preview.skipped > 0) ImportStat("跳过", preview.skipped)
                    if (preview.logs > 0) ImportStat("打卡", preview.logs)
                }
                if (preview.samples.isNotEmpty()) {
                    Text("内容预览", color = LedgerInk, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        preview.samples.forEach { sample ->
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    sample.word,
                                    color = LedgerBlueDark,
                                    fontFamily = FontFamily.Serif,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 16.sp,
                                    modifier = Modifier.width(120.dp),
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    sample.meaning ?: "暂无释义",
                                    color = if (sample.meaning == null) LedgerMuted else LedgerInk,
                                    fontSize = 13.sp,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it.take(120) },
                    modifier = Modifier.fillMaxWidth(),
                    enabled = !busy,
                    singleLine = true,
                    label = { Text("词书名") },
                    shape = RoundedCornerShape(12.dp),
                )
                if (preview.logs > 0) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .clickable(enabled = !busy) { includeAnki = !includeAnki }
                            .padding(vertical = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Checkbox(
                            checked = includeAnki,
                            onCheckedChange = { includeAnki = it },
                            enabled = !busy,
                        )
                        Text("同时导入 Anki 打卡历史", color = LedgerInk, fontSize = 13.sp)
                    }
                }
                if (error != null) {
                    Text(error, color = LedgerRed, style = MaterialTheme.typography.bodyMedium)
                }
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End),
                ) {
                    TextButton(onClick = onCancel, enabled = !busy) { Text("取消") }
                    BlueActionButton(
                        text = if (busy) "正在导入…" else "导入",
                        onClick = { onConfirm(name.trim(), includeAnki) },
                        enabled = !busy,
                        height = 42,
                    )
                }
            }
        }
    }
}

private val LedgerCartColor: Color @Composable get() = LedgerHead

@Composable
private fun ImportStat(label: String, value: Int) {
    Column {
        Text(label, color = LedgerMuted, fontSize = 11.sp)
        Text(value.toString(), color = LedgerInk, fontWeight = FontWeight.SemiBold, fontSize = 15.sp)
    }
}

@Composable
fun EditWordDialog(
    word: WordItem,
    busy: Boolean,
    error: String?,
    onSave: (String, String) -> Unit,
    onDismiss: () -> Unit,
) {
    var definition by rememberSaveable(word.wordId, word.meaning, word.original) {
        mutableStateOf(word.meaning.orEmpty())
    }
    var note by rememberSaveable(word.wordId, word.note) {
        mutableStateOf(word.note.orEmpty())
    }
    Dialog(
        onDismissRequest = { if (!busy) onDismiss() },
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        AnimatedDialogSurface(
            modifier = Modifier
                .padding(20.dp)
                .widthIn(max = 500.dp)
                .fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier
                    .verticalScroll(rememberScrollState())
                    .padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("改写", style = MaterialTheme.typography.titleLarge, color = LedgerInk)
                        Text(
                            "释义和助记会跨词书共享，只保存在这台设备上。",
                            style = MaterialTheme.typography.bodySmall,
                            color = LedgerMuted,
                        )
                    }
                    IconButton(onClick = { if (!busy) onDismiss() }, enabled = !busy) {
                        Icon(
                            painter = painterResource(R.drawable.ic_close),
                            contentDescription = "关闭改写",
                            tint = LedgerMuted,
                        )
                    }
                }
                Text(
                    word.word,
                    color = LedgerBlueDark,
                    fontFamily = FontFamily.Serif,
                    fontWeight = FontWeight.Bold,
                    fontSize = 28.sp,
                    lineHeight = 34.sp,
                )
                OutlinedTextField(
                    value = definition,
                    onValueChange = { definition = it },
                    modifier = Modifier.fillMaxWidth(),
                    enabled = !busy,
                    label = { Text("中文释义") },
                    supportingText = if (!word.original.isNullOrBlank()) {
                        { Text("留空可恢复原书释义") }
                    } else null,
                    minLines = 3,
                    maxLines = 6,
                    shape = RoundedCornerShape(12.dp),
                )
                OutlinedTextField(
                    value = note,
                    onValueChange = { note = it },
                    modifier = Modifier.fillMaxWidth(),
                    enabled = !busy,
                    label = { Text("助记") },
                    placeholder = { Text("写一句自己的记忆方法…") },
                    minLines = 3,
                    maxLines = 6,
                    shape = RoundedCornerShape(12.dp),
                )
                if (error != null) {
                    Text(error, color = LedgerRed, style = MaterialTheme.typography.bodyMedium)
                }
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End),
                ) {
                    TextButton(onClick = onDismiss, enabled = !busy) { Text("取消") }
                    BlueActionButton(
                        text = if (busy) "正在保存…" else "保存",
                        onClick = { onSave(definition, note) },
                        enabled = !busy,
                        height = 42,
                    )
                }
            }
        }
    }
}

@Composable
fun LedgerDrawer(
    books: List<BookSummary>,
    activeBookId: String?,
    onBook: (String) -> Unit,
    onPickFile: () -> Unit,
    onOpenSettings: () -> Unit,
    onResetBook: (String) -> Unit,
    onDeleteBook: (String) -> Unit,
    busy: Boolean = false,
) {
    var confirmReset by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    val activeBook = books.firstOrNull { it.id == activeBookId }
    ModalDrawerSheet(
        modifier = Modifier.width(310.dp),
        drawerShape = RoundedCornerShape(topEnd = 22.dp, bottomEnd = 22.dp),
        drawerContainerColor = LedgerPaper,
        drawerContentColor = LedgerInk,
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 16.dp, vertical = 20.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            BrandMark(compact = true, modifier = Modifier.padding(start = 8.dp, bottom = 6.dp))
            Text(
                "词书",
                color = LedgerMuted,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(start = 8.dp),
            )
            Column(
                modifier = Modifier
                    .weight(1f)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                if (books.isEmpty()) {
                    Text(
                        "还没有词书",
                        color = LedgerMuted,
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.padding(8.dp),
                    )
                }
                books.forEach { book ->
                    val selected = book.id == activeBookId
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (selected) LedgerBlueSoft else Color.Transparent)
                            .clickable { onBook(book.id) }
                            .padding(horizontal = 12.dp, vertical = 11.dp),
                    ) {
                        Text(
                            book.name,
                            color = if (selected) LedgerBlueDark else LedgerInk,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                            fontSize = 14.sp,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            "${book.wordCount} 词 · ${book.chapters.count { it.isNotBlank() }} 章",
                            color = LedgerMuted,
                            fontSize = 12.sp,
                        )
                    }
                }
            }
            HorizontalDivider(color = LedgerLine)
            if (activeBook != null) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OutlinedButton(
                        onClick = { confirmReset = true },
                        enabled = !busy,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp),
                        contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp),
                    ) {
                        Text("重学本词书", fontSize = 13.sp, maxLines = 1)
                    }
                    OutlinedButton(
                        onClick = { confirmDelete = true },
                        enabled = !busy,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(10.dp),
                        contentPadding = PaddingValues(horizontal = 6.dp, vertical = 0.dp),
                        border = BorderStroke(1.dp, LedgerRed.copy(alpha = 0.45f)),
                    ) {
                        Text("删除词书", color = LedgerRed, fontSize = 13.sp, maxLines = 1)
                    }
                }
            }
            DrawerAction("导入词书", onPickFile)
            DrawerAction("设置与同步", onOpenSettings)
            Text(
                "单词簿 LexLedger · 0.1.5.1",
                color = LedgerMuted.copy(alpha = 0.8f),
                fontSize = 11.sp,
                modifier = Modifier.padding(start = 8.dp, top = 4.dp),
            )
        }
    }
    if (confirmReset && activeBook != null) {
        ConfirmDialog(
            title = "重学整个词书？",
            message = "将清除《${activeBook.name}》的全部学习进度、复习排期、打卡记录和星标，并重置快速刷词位置。助记、个人释义和已斩状态保留。此操作无法撤销。",
            confirmLabel = "确认重学",
            enabled = !busy,
            onConfirm = {
                confirmReset = false
                onResetBook(activeBook.id)
            },
            onDismiss = { confirmReset = false },
        )
    }
    if (confirmDelete && activeBook != null) {
        ConfirmDialog(
            title = "删除词书？",
            message = "将删除《${activeBook.name}》及其全部学习进度，删除后无法恢复。跨词书共享的助记、个人释义和已斩状态不会被删除。",
            confirmLabel = "确认删除",
            danger = true,
            enabled = !busy,
            onConfirm = {
                confirmDelete = false
                onDeleteBook(activeBook.id)
            },
            onDismiss = { confirmDelete = false },
        )
    }
}

@Composable
private fun ConfirmDialog(
    title: String,
    message: String,
    confirmLabel: String,
    enabled: Boolean,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    danger: Boolean = false,
) {
    Dialog(
        onDismissRequest = { if (enabled) onDismiss() },
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        AnimatedDialogSurface(
            modifier = Modifier
                .padding(24.dp)
                .widthIn(max = 440.dp)
                .fillMaxWidth(),
            shape = RoundedCornerShape(24.dp),
            shadowElevation = 10.dp,
        ) {
            Column(
                modifier = Modifier.padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Text(title, color = LedgerInk, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                Text(message, color = LedgerMuted, style = MaterialTheme.typography.bodyMedium)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TextButton(onClick = onDismiss, enabled = enabled) { Text("取消") }
                    Button(
                        onClick = onConfirm,
                        enabled = enabled,
                        shape = RoundedCornerShape(12.dp),
                        colors = if (danger) ButtonDefaults.buttonColors(containerColor = LedgerRed)
                        else ButtonDefaults.buttonColors(),
                    ) { Text(confirmLabel) }
                }
            }
        }
    }
}

@Composable
private fun DrawerAction(label: String, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .bouncyClickable(pressedScale = 0.985f, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, color = LedgerInk, fontSize = 15.sp, fontWeight = FontWeight.Medium)
    }
}

@Composable
fun CompletionMark(modifier: Modifier = Modifier) {
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { shown = true }
    val pop by animateFloatAsState(
        targetValue = if (shown) 1f else 0.35f,
        animationSpec = LedgerMotion.ToggleSpring,
        label = "completionPop",
    )
    val tint by animateColorAsState(
        targetValue = if (shown) LedgerBlue else Color.Transparent,
        animationSpec = tween(360),
        label = "completionTint",
    )
    Box(
        modifier = modifier
            .size(74.dp)
            .graphicsLayer {
                scaleX = pop
                scaleY = pop
                alpha = pop.coerceIn(0f, 1f)
            }
            .clip(CircleShape)
            .background(LedgerBlueSoft),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_check),
            contentDescription = null,
            tint = tint,
            modifier = Modifier.size(38.dp),
        )
    }
}

@Composable
fun TableLoadingPlaceholder(modifier: Modifier = Modifier) {
    Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        CircularProgressIndicator(color = LedgerBlue, strokeWidth = 2.dp, modifier = Modifier.size(26.dp))
    }
}
