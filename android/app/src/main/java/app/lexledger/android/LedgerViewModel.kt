package app.lexledger.android

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONObject
import uniffi.lexledger_bindings.Backend
import java.io.File
import java.util.TimeZone

class LedgerApiException(val code: String, override val message: String) : Exception(message)

internal fun userFacingError(error: Throwable): String {
    if (error is LedgerApiException) {
        if (error.message.isNotBlank()) return error.message
        return when (error.code) {
            "stale_session" -> "背诵会话已结束，请重新开始"
            "stale_task" -> "该词已不是当前题目，请刷新后重试"
            "import_error" -> "无法解析所选词书文件"
            "empty_book" -> "没有可导入的词条"
            "not_found" -> "找不到所需的数据"
            "answer_conflict" -> "该题已经作答"
            else -> "操作失败，请重试"
        }
    }
    return "操作失败，请检查后再试"
}

class LedgerRepository(filesDir: File) : AutoCloseable {
    private val mutex = Mutex()
    private val userDb = File(filesDir, "lexledger-user.db")
    private val lexiconDb = File(filesDir, "lexledger-lexicon.db")
    private var backend: Backend? = null

    suspend fun call(method: String, params: JSONObject = JSONObject()): JSONObject =
        withContext(Dispatchers.IO) {
            mutex.withLock {
                val db = backend ?: try {
                    Backend(userDb.absolutePath, lexiconDb.absolutePath).also { backend = it }
                } catch (error: Exception) {
                    throw LedgerApiException("open", "无法打开本机词库，请检查存储空间后重试")
                }
                val request = JSONObject()
                    .put("apiVersion", 1)
                    .put("method", method)
                    .put("params", params)
                val response = try {
                    JSONObject(db.callJson(request.toString()))
                } catch (error: Exception) {
                    throw LedgerApiException("bridge_error", "本机后端暂时不可用，请重试")
                }
                if (response.optBoolean("ok", false)) {
                    response.optJSONObject("result") ?: JSONObject()
                } else {
                    val failure = response.optJSONObject("error")
                    throw LedgerApiException(
                        failure?.optString("code", "unknown") ?: "unknown",
                        failure?.optString("message", "操作失败，请重试") ?: "操作失败，请重试",
                    )
                }
            }
        }

    override fun close() {
        val current = backend
        backend = null
        try {
            current?.close()
        } catch (_: Exception) {
            // Closing the native handle is best effort during process teardown.
        }
    }
}

data class LedgerUiState(
    val loading: Boolean = true,
    val fatalError: String? = null,
    val error: String? = null,
    val notice: String? = null,
    val books: List<BookSummary> = emptyList(),
    val activeBookId: String? = null,
    val settings: SettingsState? = null,
    val rows: List<WordItem> = emptyList(),
    val rowsTotal: Int = 0,
    val page: Int = 0,
    val chapter: String? = null,
    val filter: WordFilter = WordFilter.ALL,
    val query: String = "",
    val plan: PlanStats = PlanStats(),
    val study: StudySummary? = null,
    val sessionRows: List<SessionRow> = emptyList(),
    val activeRow: SessionRow? = null,
    val fullStudyRows: Boolean = false,
    val revealedWords: Map<String, WordItem> = emptyMap(),
    val studyBusy: Boolean = false,
    val importPreview: DraftPreview? = null,
    val importDefaultName: String = "",
    val importBusy: Boolean = false,
    val importError: String? = null,
    val editTarget: WordItem? = null,
    val editBusy: Boolean = false,
    val editError: String? = null,
) {
    val activeBook: BookSummary? get() = books.firstOrNull { it.id == activeBookId }
}

private data class LibraryData(
    val rows: List<WordItem>,
    val total: Int,
    val plan: PlanStats,
    val page: Int,
)

class LedgerViewModel(application: Application) : AndroidViewModel(application) {
    private val repository = LedgerRepository(application.filesDir)
    private val _state = MutableStateFlow(LedgerUiState())
    val state = _state.asStateFlow()

    private var searchJob: Job? = null
    private var libraryRequest = 0

    init {
        viewModelScope.launch {
            refreshAllNow(initial = true)
        }
    }

    suspend fun call(method: String, params: JSONObject = JSONObject()): JSONObject =
        repository.call(method, params)

    private fun timezoneOffsetMinutes(): Int = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000

    private suspend fun computeLibrary(snapshot: LedgerUiState): LibraryData {
        val bookId = snapshot.activeBookId ?: return LibraryData(emptyList(), 0, PlanStats(), 0)
        val now = System.currentTimeMillis()
        val plan = parsePlan(
            repository.call(
                "plan_study",
                JSONObject()
                    .put("bookId", bookId)
                    .put("nowMs", now)
                    .put("timezoneOffsetMinutes", timezoneOffsetMinutes()),
            ),
        )
        var pageIndex = snapshot.page.coerceAtLeast(0)
        while (true) {
            val params = JSONObject()
                .put("bookId", bookId)
                .put("query", snapshot.query.trim())
                .put("filter", snapshot.filter.key)
                .put("offset", pageIndex * PAGE_SIZE)
                .put("limit", PAGE_SIZE)
            snapshot.chapter?.let { params.put("chapter", it) }
            val result = repository.call("query_words", params)
            val parsed = parsePage(result)
            if (parsed.rows.isEmpty() && pageIndex > 0 && parsed.total > 0) {
                pageIndex = ((parsed.total - 1) / PAGE_SIZE).coerceAtLeast(0)
                continue
            }
            return LibraryData(parsed.rows, parsed.total, plan, pageIndex)
        }
    }

    private fun parsePage(result: JSONObject): PageResult {
        val rows = ArrayList<WordItem>()
        result.optJSONArray("rows")?.let { array ->
            for (i in 0 until array.length()) {
                array.optJSONObject(i)?.let { rows += parseWord(it) }
            }
        }
        return PageResult(rows, result.optInt("offset", 0), result.optInt("total", rows.size))
    }

    private suspend fun refreshAllNow(initial: Boolean) {
        if (initial) _state.update { it.copy(loading = true) }
        try {
            val previous = _state.value
            val oldActive = previous.activeBookId
            val oldStudy = previous.study
            val books = parseBooks(repository.call("list_books"))
            val settings = parseSettings(repository.call("get_settings"))
            val activeId = books.firstOrNull { it.id == settings.active }?.id
                ?: books.firstOrNull()?.id
            val validStudy = if (oldStudy == null) null else try {
                parseStudySummary(repository.call("get_session", JSONObject().put("sessionId", oldStudy.id)))
            } catch (error: LedgerApiException) {
                if (error.code == "stale_session") null else oldStudy
            }
            val changedBook = activeId != oldActive
            var next = _state.value.copy(
                loading = false,
                fatalError = null,
                books = books,
                activeBookId = activeId,
                settings = settings,
                study = validStudy,
                sessionRows = if (validStudy == null) emptyList() else _state.value.sessionRows,
                activeRow = if (validStudy == null) null else _state.value.activeRow,
                revealedWords = if (validStudy == null) emptyMap() else _state.value.revealedWords,
                fullStudyRows = if (validStudy == null) false else _state.value.fullStudyRows,
                chapter = if (changedBook) null else _state.value.chapter,
                filter = if (changedBook) WordFilter.ALL else _state.value.filter,
                query = if (changedBook) "" else _state.value.query,
                page = if (changedBook) 0 else _state.value.page,
            )
            if (activeId != null) {
                val data = computeLibrary(next)
                next = next.copy(
                    rows = data.rows,
                    rowsTotal = data.total,
                    plan = data.plan,
                    page = data.page,
                )
            } else {
                next = next.copy(rows = emptyList(), rowsTotal = 0, plan = PlanStats(), page = 0)
            }
            libraryRequest++
            _state.update {
                it.copy(
                    loading = next.loading,
                    fatalError = null,
                    books = next.books,
                    activeBookId = next.activeBookId,
                    settings = next.settings,
                    rows = next.rows,
                    rowsTotal = next.rowsTotal,
                    page = next.page,
                    chapter = next.chapter,
                    filter = next.filter,
                    query = next.query,
                    plan = next.plan,
                    study = next.study,
                    sessionRows = next.sessionRows,
                    activeRow = next.activeRow,
                    fullStudyRows = next.fullStudyRows,
                    revealedWords = next.revealedWords,
                )
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            _state.update {
                if (initial || it.books.isEmpty()) {
                    it.copy(loading = false, fatalError = userFacingError(error))
                } else {
                    it.copy(loading = false, error = userFacingError(error))
                }
            }
        }
    }

    private suspend fun loadLibraryForRequest(request: Int) {
        val snapshot = _state.value
        if (snapshot.activeBookId == null) {
            _state.update { it.copy(rows = emptyList(), rowsTotal = 0, plan = PlanStats(), page = 0) }
            return
        }
        val data = computeLibrary(snapshot)
        if (request != libraryRequest) return
        _state.update {
            it.copy(
                rows = data.rows,
                rowsTotal = data.total,
                plan = data.plan,
                page = data.page,
            )
        }
    }

    private fun reloadLibrary() {
        val request = ++libraryRequest
        viewModelScope.launch {
            try {
                loadLibraryForRequest(request)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                if (request == libraryRequest) _state.update { it.copy(error = userFacingError(error)) }
            }
        }
    }

    fun reloadAfterSettings() {
        viewModelScope.launch { refreshAllNow(initial = false) }
    }

    fun retryInitialLoad() {
        viewModelScope.launch { refreshAllNow(initial = true) }
    }

    fun selectBook(bookId: String) {
        val current = _state.value
        if (bookId == current.activeBookId) return
        viewModelScope.launch {
            try {
                current.study?.let { study ->
                    try {
                        repository.call("end_session", JSONObject().put("sessionId", study.id))
                    } catch (_: LedgerApiException) {
                    }
                }
                repository.call("select_book", JSONObject().put("bookId", bookId))
                _state.update {
                    it.copy(
                        activeBookId = bookId,
                        chapter = null,
                        filter = WordFilter.ALL,
                        query = "",
                        page = 0,
                        study = null,
                        sessionRows = emptyList(),
                        activeRow = null,
                        fullStudyRows = false,
                        revealedWords = emptyMap(),
                        studyBusy = false,
                    )
                }
                val request = ++libraryRequest
                loadLibraryForRequest(request)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                _state.update { it.copy(error = userFacingError(error)) }
            }
        }
    }

    fun onFilterChange(filter: WordFilter) {
        val current = _state.value
        if (current.study != null || current.filter == filter) return
        _state.update { it.copy(filter = filter, page = 0) }
        reloadLibrary()
    }

    fun onChapterChange(chapter: String?) {
        val current = _state.value
        if (current.study != null || current.chapter == chapter) return
        _state.update { it.copy(chapter = chapter, page = 0) }
        reloadLibrary()
    }

    fun onQueryChange(value: String) {
        if (_state.value.study != null) return
        _state.update { it.copy(query = value.take(120)) }
        searchJob?.cancel()
        searchJob = viewModelScope.launch {
            delay(260)
            reloadLibrary()
        }
    }

    fun submitSearch() {
        if (_state.value.study != null) return
        searchJob?.cancel()
        _state.update { it.copy(page = 0) }
        reloadLibrary()
    }

    fun changePage(delta: Int) {
        val current = _state.value
        if (current.study != null) return
        val pages = ((current.rowsTotal + PAGE_SIZE - 1) / PAGE_SIZE).coerceAtLeast(1)
        val target = (current.page + delta).coerceIn(0, pages - 1)
        if (target == current.page) return
        _state.update { it.copy(page = target) }
        reloadLibrary()
    }

    fun startStudy(mode: String = "main", fullRows: Boolean) {
        val current = _state.value
        val bookId = current.activeBookId ?: return
        if (current.studyBusy) return
        viewModelScope.launch {
            _state.update { it.copy(studyBusy = true, error = null, notice = null) }
            try {
                val now = System.currentTimeMillis()
                val summary = parseStudySummary(
                    repository.call(
                        "start_session",
                        JSONObject()
                            .put("bookId", bookId)
                            .put("mode", mode)
                            .put("nowMs", now)
                            .put("timezoneOffsetMinutes", timezoneOffsetMinutes())
                            .put("minIntervalDays", 0),
                    ),
                )
                if (summary.total == 0) {
                    try {
                        repository.call("end_session", JSONObject().put("sessionId", summary.id))
                    } catch (_: LedgerApiException) {
                    }
                    _state.update {
                        it.copy(
                            studyBusy = false,
                            notice = if (mode == "shuffled") "还没有可随机复习的已学单词" else "当前没有需要复习的单词",
                        )
                    }
                    return@launch
                }
                _state.update {
                    it.copy(
                        study = summary,
                        sessionRows = emptyList(),
                        activeRow = null,
                        fullStudyRows = fullRows,
                        revealedWords = emptyMap(),
                        chapter = null,
                        filter = WordFilter.ALL,
                        query = "",
                    )
                }
                loadStudyWindow(fullRows, fullRows)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                _state.update { it.copy(studyBusy = false, error = userFacingError(error)) }
            }
        }
    }

    private suspend fun loadStudyWindow(fullRows: Boolean, autoRevealActive: Boolean) {
        val study = _state.value.study ?: return
        val sessionId = study.id
        try {
            if (fullRows) {
                val all = ArrayList<SessionRow>()
                var offset = 0
                var total = study.total
                var latest = study
                while (offset < total) {
                    val window = parseSessionWindow(
                        repository.call(
                            "get_session_window",
                            JSONObject()
                                .put("sessionId", sessionId)
                                .put("offset", offset)
                                .put("limit", 250),
                        ),
                    )
                    latest = window.session
                    total = window.total
                    if (window.rows.isEmpty()) break
                    all += window.rows
                    offset += window.rows.size
                }
                val active = all.firstOrNull { it.state == "active" }
                _state.update {
                    it.copy(
                        study = latest,
                        sessionRows = all,
                        fullStudyRows = true,
                        studyBusy = false,
                    )
                }
                if (autoRevealActive && active != null) {
                    fetchAndStoreWord(latest.bookId, active.word.wordId)
                }
            } else {
                val window = parseSessionWindow(
                    repository.call(
                        "get_session_window",
                        JSONObject()
                            .put("sessionId", sessionId)
                            .put("offset", study.completed)
                            .put("limit", 1),
                    ),
                )
                val row = window.rows.firstOrNull { it.state == "active" } ?: window.rows.firstOrNull()
                _state.update {
                    it.copy(
                        study = window.session,
                        activeRow = row,
                        fullStudyRows = false,
                        studyBusy = false,
                    )
                }
                if (autoRevealActive && row != null) {
                    fetchAndStoreWord(window.session.bookId, row.word.wordId)
                }
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            _state.update { it.copy(studyBusy = false, error = userFacingError(error)) }
        }
    }

    private suspend fun fetchAndStoreWord(bookId: String, wordId: String): WordItem? {
        return try {
            val detail = parseWord(
                repository.call("get_word", JSONObject().put("bookId", bookId).put("wordId", wordId)),
            )
            _state.update { it.copy(revealedWords = it.revealedWords + (wordId to detail)) }
            detail
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            _state.update { it.copy(error = userFacingError(error)) }
            null
        }
    }

    fun ensureTabletStudy() {
        val current = _state.value
        val study = current.study ?: return
        if (current.fullStudyRows && (study.total == 0 || current.sessionRows.size >= study.total)) return
        viewModelScope.launch {
            _state.update { it.copy(studyBusy = true) }
            loadStudyWindow(fullRows = true, autoRevealActive = true)
        }
    }

    fun ensurePhoneStudy() {
        val current = _state.value
        val study = current.study ?: return
        if (!current.fullStudyRows && (study.remaining == 0 || current.activeRow != null)) return
        viewModelScope.launch {
            _state.update { it.copy(studyBusy = true) }
            loadStudyWindow(fullRows = false, autoRevealActive = false)
        }
    }

    fun answer(ok: Boolean, fullRows: Boolean) {
        val current = _state.value
        val study = current.study ?: return
        if (current.studyBusy) return
        val row = if (fullRows) {
            current.sessionRows.firstOrNull { it.state == "active" }
        } else {
            current.activeRow?.takeIf { it.state == "active" }
        } ?: return
        viewModelScope.launch {
            _state.update { it.copy(studyBusy = true, error = null) }
            try {
                val summary = parseStudySummary(
                    repository.call(
                        "answer",
                        JSONObject()
                            .put("sessionId", study.id)
                            .put("taskId", row.taskId)
                            .put("ok", ok)
                            .put("atMs", System.currentTimeMillis()),
                    ),
                )
                _state.update {
                    it.copy(
                        study = summary,
                        revealedWords = it.revealedWords - row.word.wordId,
                    )
                }
                loadStudyWindow(fullRows, fullRows)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: LedgerApiException) {
                if (error.code == "stale_session" || error.code == "stale_task") {
                    _state.update { it.copy(studyBusy = false, error = userFacingError(error)) }
                } else {
                    _state.update { it.copy(studyBusy = false, error = userFacingError(error)) }
                }
            } catch (error: Exception) {
                _state.update { it.copy(studyBusy = false, error = userFacingError(error)) }
            }
        }
    }

    fun correctPrevious(fullRows: Boolean) {
        val current = _state.value
        val study = current.study ?: return
        if (current.studyBusy || !study.canMarkPreviousWrong) return
        viewModelScope.launch {
            _state.update { it.copy(studyBusy = true, error = null) }
            try {
                val previous = parseSessionWindow(
                    repository.call(
                        "get_session_window",
                        JSONObject()
                            .put("sessionId", study.id)
                            .put("offset", (study.completed - 1).coerceAtLeast(0))
                            .put("limit", 1),
                    ),
                ).rows.lastOrNull { it.state == "answered" }
                val answerId = previous?.answerId
                if (answerId != null) {
                    val summary = parseStudySummary(
                        repository.call(
                            "correct_answer",
                            JSONObject()
                                .put("sessionId", study.id)
                                .put("answerId", answerId)
                                .put("ok", false),
                        ),
                    )
                    _state.update { it.copy(study = summary) }
                    loadStudyWindow(fullRows, fullRows)
                } else {
                    _state.update { it.copy(studyBusy = false, notice = "没有可改判的上一词") }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                _state.update { it.copy(studyBusy = false, error = userFacingError(error)) }
            }
        }
    }

    fun exitStudy() {
        val current = _state.value
        val study = current.study ?: return
        if (current.studyBusy) return
        viewModelScope.launch {
            _state.update { it.copy(studyBusy = true, error = null) }
            try {
                repository.call("end_session", JSONObject().put("sessionId", study.id))
            } catch (error: LedgerApiException) {
                if (error.code != "stale_session") {
                    _state.update { it.copy(studyBusy = false, error = userFacingError(error)) }
                    return@launch
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
            }
            _state.update {
                it.copy(
                    study = null,
                    sessionRows = emptyList(),
                    activeRow = null,
                    fullStudyRows = false,
                    studyBusy = false,
                    revealedWords = emptyMap(),
                    notice = "已退出背诵",
                )
            }
            reloadLibrary()
        }
    }

    fun revealWord(word: WordItem) {
        val current = _state.value
        val bookId = current.activeBookId ?: current.study?.bookId ?: return
        if (current.revealedWords.containsKey(word.wordId)) return
        viewModelScope.launch {
            fetchAndStoreWord(bookId, word.wordId)
        }
    }

    fun beginEdit(word: WordItem) {
        val current = _state.value
        val bookId = current.activeBookId ?: current.study?.bookId ?: return
        viewModelScope.launch {
            _state.update { it.copy(error = null) }
            try {
                val detail = parseWord(
                    repository.call("get_word", JSONObject().put("bookId", bookId).put("wordId", word.wordId)),
                )
                _state.update { it.copy(editTarget = detail, editError = null) }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                _state.update { it.copy(error = userFacingError(error)) }
            }
        }
    }

    fun savePersonal(word: WordItem, definition: String, note: String) {
        if (_state.value.editBusy) return
        viewModelScope.launch {
            _state.update { it.copy(editBusy = true, editError = null) }
            try {
                repository.call(
                    "set_personal",
                    JSONObject()
                        .put("wordKey", word.wordKey)
                        .put("field", "definition")
                        .put("value", definition),
                )
                repository.call(
                    "set_personal",
                    JSONObject()
                        .put("wordKey", word.wordKey)
                        .put("field", "note")
                        .put("value", note),
                )
                _state.update { it.copy(editTarget = null, editBusy = false) }
                val current = _state.value
                val bookId = current.activeBookId ?: current.study?.bookId
                if (bookId != null) {
                    val detail = parseWord(
                        repository.call("get_word", JSONObject().put("bookId", bookId).put("wordId", word.wordId)),
                    )
                    applyWordLocally(word.wordId) { detail }
                }
                if (_state.value.study == null) reloadLibrary()
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                _state.update { it.copy(editBusy = false, editError = userFacingError(error)) }
            }
        }
    }

    fun dismissEditor() {
        if (!_state.value.editBusy) _state.update { it.copy(editTarget = null, editError = null) }
    }

    private fun applyWordLocally(wordId: String, transform: (WordItem) -> WordItem) {
        _state.update { current ->
            current.copy(
                rows = current.rows.map { if (it.wordId == wordId) transform(it) else it },
                sessionRows = current.sessionRows.map { row ->
                    if (row.word.wordId == wordId) row.copy(word = transform(row.word)) else row
                },
                activeRow = current.activeRow?.let { row ->
                    if (row.word.wordId == wordId) row.copy(word = transform(row.word)) else row
                },
                revealedWords = current.revealedWords.mapValues { (key, value) ->
                    if (key == wordId) transform(value) else value
                },
            )
        }
    }

    fun toggleStar(word: WordItem) {
        val current = _state.value
        val bookId = current.activeBookId ?: current.study?.bookId ?: return
        val target = !word.star
        viewModelScope.launch {
            try {
                repository.call(
                    "set_star",
                    JSONObject().put("bookId", bookId).put("wordId", word.wordId).put("starred", target),
                )
                applyWordLocally(word.wordId) { it.copy(star = target) }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                _state.update { it.copy(error = userFacingError(error)) }
            }
        }
    }

    fun toggleCut(word: WordItem) {
        val current = _state.value
        val bookId = current.activeBookId ?: current.study?.bookId ?: return
        val target = !word.cut
        if (current.study != null && current.studyBusy) return
        viewModelScope.launch {
            _state.update { it.copy(studyBusy = it.study != null, error = null) }
            try {
                repository.call("set_cut", JSONObject().put("wordKey", word.wordKey).put("cut", target))
                applyWordLocally(word.wordId) { it.copy(cut = target) }
                val after = _state.value
                val study = after.study
                if (study != null) {
                    try {
                        val summary = parseStudySummary(
                            repository.call("get_session", JSONObject().put("sessionId", study.id)),
                        )
                        _state.update { it.copy(study = summary) }
                        loadStudyWindow(after.fullStudyRows, after.fullStudyRows)
                    } catch (error: LedgerApiException) {
                        if (error.code == "stale_session") {
                            _state.update {
                                it.copy(study = null, sessionRows = emptyList(), activeRow = null, studyBusy = false)
                            }
                            reloadLibrary()
                        } else {
                            _state.update { it.copy(studyBusy = false, error = userFacingError(error)) }
                        }
                    }
                } else {
                    if (bookId.isNotBlank()) reloadLibrary()
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                _state.update { it.copy(studyBusy = false, error = userFacingError(error)) }
            }
        }
    }

    fun prepareImport(fileName: String, bytes: ByteArray) {
        if (_state.value.importBusy) return
        viewModelScope.launch {
            _state.update { it.copy(importBusy = true, importError = null, error = null) }
            try {
                val params = withContext(Dispatchers.Default) {
                    JSONObject()
                        .put("name", fileName)
                        .put("content", byteArrayToJsonArray(bytes))
                }
                val preview = parseDraft(repository.call("prepare_file", params))
                if (preview.total == 0) {
                    try {
                        repository.call("discard_import", JSONObject().put("draftId", preview.draftId))
                    } catch (_: Exception) {
                    }
                    _state.update { it.copy(importBusy = false, notice = "没有找到可导入的词条") }
                } else {
                    val defaultName = preview.name
                        ?: fileName.substringBeforeLast('.').trim().ifBlank { "未命名词书" }
                    _state.update {
                        it.copy(
                            importPreview = preview,
                            importDefaultName = defaultName,
                            importBusy = false,
                            importError = null,
                        )
                    }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                _state.update { it.copy(importBusy = false, importError = userFacingError(error)) }
            }
        }
    }

    fun reportImportError(message: String) {
        _state.update { it.copy(error = message) }
    }

    fun confirmImport(name: String, includeAnki: Boolean) {
        val preview = _state.value.importPreview ?: return
        if (_state.value.importBusy) return
        viewModelScope.launch {
            _state.update { it.copy(importBusy = true, importError = null) }
            try {
                val result = repository.call(
                    "commit_import",
                    JSONObject()
                        .put("draftId", preview.draftId)
                        .put("name", name)
                        .put("includeAnki", includeAnki),
                )
                val count = result.optInt("wordCount", 0)
                _state.update {
                    it.copy(
                        importPreview = null,
                        importBusy = false,
                        importError = null,
                        study = null,
                        sessionRows = emptyList(),
                        activeRow = null,
                        fullStudyRows = false,
                        revealedWords = emptyMap(),
                        chapter = null,
                        filter = WordFilter.ALL,
                        query = "",
                        page = 0,
                        notice = "已导入 $count 个词条",
                    )
                }
                refreshAllNow(initial = false)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                _state.update { it.copy(importBusy = false, importError = userFacingError(error)) }
            }
        }
    }

    fun cancelImport() {
        val preview = _state.value.importPreview ?: return
        if (_state.value.importBusy) return
        viewModelScope.launch {
            try {
                repository.call("discard_import", JSONObject().put("draftId", preview.draftId))
            } catch (_: Exception) {
            }
            _state.update { it.copy(importPreview = null, importBusy = false, importError = null) }
        }
    }

    fun clearNotice() = _state.update { it.copy(notice = null) }

    fun dismissError() = _state.update { it.copy(error = null) }

    override fun onCleared() {
        searchJob?.cancel()
        repository.close()
        super.onCleared()
    }

    companion object {
        const val PAGE_SIZE = 80
    }
}
