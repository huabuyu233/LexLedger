package app.lexledger.android

import org.json.JSONArray
import org.json.JSONObject

internal fun JSONObject.textOrNull(key: String): String? {
    if (!has(key) || isNull(key)) return null
    return optString(key, "")
}

internal fun JSONObject.nonBlankText(key: String): String? = textOrNull(key)?.takeIf { it.isNotBlank() }

internal fun JSONObject.optNullableBoolean(key: String): Boolean? {
    if (!has(key) || isNull(key)) return null
    return optBoolean(key)
}

internal fun JSONObject.optNullableLong(key: String): Long? {
    if (!has(key) || isNull(key)) return null
    return optLong(key)
}

enum class WordFilter(val key: String, val label: String) {
    ALL("all", "全部"),
    STARRED("starred", "标星"),
    WRONG("wrong", "错词"),
    CUT("cut", "已斩"),
}

enum class StudyMode(val label: String) {
    MAIN("正序背诵"),
    SHUFFLED("乱序背诵"),
    QUICK("快速刷词"),
}

data class BookSummary(
    val id: String,
    val name: String,
    val wordCount: Int,
    val chapters: List<String>,
)

data class HistoryLog(
    val id: String,
    val ok: Boolean,
    val at: Long,
    val practice: Boolean,
)

data class WordItem(
    val wordId: String,
    val globalId: String,
    val wordKey: String,
    val word: String,
    val chapter: String,
    val number: Int,
    val phonetic: String,
    val label: String,
    val meaning: String?,
    val original: String?,
    val note: String?,
    val star: Boolean,
    val cut: Boolean,
    val history: List<HistoryLog>,
    val hasCard: Boolean,
) {
    val phoneticLine: String
        get() {
            val ipa = phonetic.trim()
            if (ipa.isEmpty()) return ""
            val rendered = when {
                ipa.startsWith("/") || ipa.startsWith("[") -> ipa
                else -> "/$ipa/"
            }
            return "${label.ifBlank { "音标" }} $rendered"
        }
}

data class PageResult(
    val rows: List<WordItem>,
    val offset: Int,
    val total: Int,
)

enum class QuickAction(val wireName: String) {
    RESUME("resume"), PREVIOUS("previous"), NEXT("next"), PEEK("peek"), RESTART("restart")
}

data class QuickFrame(
    val word: String?,
    val position: Int,
    val total: Int,
    val previous: String?,
    val next: String?,
    val details: WordItem?,
    val wordId: String? = null,
)

data class QuickBrowseState(
    val frame: QuickFrame? = null,
    val busy: Boolean = false,
    val error: String? = null,
)

internal fun parseQuickFrame(result: JSONObject) = QuickFrame(
    word = result.optJSONObject("current")?.getString("word"),
    position = result.optInt("index", -1) + 1,
    total = result.getInt("total"),
    previous = result.optJSONObject("previous")?.getString("word"),
    next = result.optJSONObject("next")?.getString("word"),
    details = result.optJSONObject("details")?.let { parseWord(it) },
    wordId = result.optJSONObject("current")?.nonBlankText("wordId"),
)

data class PlanStats(
    val due: Int = 0,
    val fresh: Int = 0,
    val practice: Int = 0,
    val graduated: Int = 0,
    val shuffledDue: Int = 0,
    val shuffledPractice: Int = 0,
    val shuffledNew: Int = 0,
) {
    val shuffledAvailable: Int get() = shuffledDue + shuffledPractice + shuffledNew
}

data class StudySummary(
    val id: String,
    val bookId: String,
    val mode: String,
    val completed: Int,
    val remaining: Int,
    val total: Int,
    val currentTaskId: String?,
    val canMarkPreviousWrong: Boolean,
    val revision: Long,
)

data class PendingAnswer(
    val taskId: String,
    val ok: Boolean,
    val word: WordItem,
    val canCorrect: Boolean = true,
)

data class SessionRow(
    val position: Int,
    val taskId: String,
    val practice: Boolean,
    val state: String,
    val answerId: String?,
    val ok: Boolean?,
    val canCorrect: Boolean,
    val word: WordItem,
)

data class SessionWindow(
    val session: StudySummary,
    val rows: List<SessionRow>,
    val offset: Int,
    val total: Int,
)

data class SettingsState(
    val active: String = "",
    val accent: String = "us",
    val hour: Int = 4,
)

data class ProfileSummary(
    val id: String,
    val name: String,
)

data class ProfilesState(
    val active: String,
    val profiles: List<ProfileSummary>,
)

data class DraftSample(
    val word: String,
    val meaning: String?,
)

data class DraftPreview(
    val draftId: String,
    val name: String?,
    val total: Int,
    val merged: Int,
    val skipped: Int,
    val logs: Int,
    val samples: List<DraftSample>,
)

internal fun parseWord(obj: JSONObject, fallbackNumber: Int = 0): WordItem {
    val history = ArrayList<HistoryLog>()
    obj.optJSONArray("history")?.let { array ->
        for (i in 0 until array.length()) {
            val item = array.optJSONObject(i) ?: continue
            history += HistoryLog(
                id = item.optString("id", ""),
                ok = item.optBoolean("ok", false),
                at = item.optLong("at", 0L),
                practice = item.optBoolean("practice", false),
            )
        }
    }
    return WordItem(
        wordId = obj.optString("wordId", ""),
        globalId = obj.optString("globalId", ""),
        wordKey = obj.optString("wordKey", obj.optString("word", "")),
        word = obj.optString("word", ""),
        chapter = obj.optString("chapter", ""),
        number = obj.optInt("number", fallbackNumber),
        phonetic = obj.optString("phonetic", ""),
        label = obj.optString("label", ""),
        meaning = obj.textOrNull("meaning"),
        original = obj.textOrNull("original"),
        note = obj.textOrNull("note"),
        star = obj.optBoolean("star", false),
        cut = obj.optBoolean("cut", false),
        history = history,
        hasCard = obj.has("card") && !obj.isNull("card"),
    )
}

internal fun parseBooks(result: JSONObject): List<BookSummary> {
    val array = result.optJSONArray("books") ?: return emptyList()
    val books = ArrayList<BookSummary>()
    for (i in 0 until array.length()) {
        val item = array.optJSONObject(i) ?: continue
        val chapters = ArrayList<String>()
        item.optJSONArray("chapters")?.let { chapterArray ->
            for (c in 0 until chapterArray.length()) {
                chapters += chapterArray.optString(c, "")
            }
        }
        books += BookSummary(
            id = item.optString("id", ""),
            name = item.optString("name", "未命名词书"),
            wordCount = item.optInt("wordCount", 0),
            chapters = chapters,
        )
    }
    return books
}

internal fun parseSettings(result: JSONObject) = SettingsState(
    active = result.optString("active", ""),
    accent = result.optString("accent", "us"),
    hour = result.optInt("hour", 4),
)

internal fun parseProfiles(result: JSONObject): ProfilesState {
    val profiles = ArrayList<ProfileSummary>()
    result.optJSONArray("profiles")?.let { array ->
        for (i in 0 until array.length()) {
            val item = array.optJSONObject(i) ?: continue
            val id = item.optString("id", "")
            if (id.isNotBlank()) profiles += ProfileSummary(id, item.optString("name", "用户"))
        }
    }
    return ProfilesState(result.optString("active", ""), profiles)
}

internal fun parsePlan(result: JSONObject) = PlanStats(
    due = result.optInt("due", 0),
    fresh = result.optInt("fresh", 0),
    practice = result.optInt("practice", 0),
    graduated = result.optInt("graduated", 0),
    shuffledDue = result.optInt("shuffledDue", 0),
    shuffledPractice = result.optInt("shuffledPractice", 0),
    shuffledNew = result.optInt("shuffledNew", 0),
)

internal fun parseStudySummary(result: JSONObject) = StudySummary(
    id = result.optString("id", ""),
    bookId = result.optString("bookId", ""),
    mode = result.optString("mode", "main"),
    completed = result.optInt("completed", 0),
    remaining = result.optInt("remaining", 0),
    total = result.optInt("total", 0),
    currentTaskId = result.nonBlankText("currentTaskId"),
    canMarkPreviousWrong = result.optBoolean("canMarkPreviousWrong", false),
    revision = result.optLong("revision", 0L),
)

internal fun parseSessionRow(obj: JSONObject): SessionRow {
    val position = obj.optInt("position", 0)
    val word = obj.optJSONObject("word")?.let { parseWord(it, position + 1) } ?: WordItem(
        wordId = "", globalId = "", wordKey = "", word = "", chapter = "", number = position + 1,
        phonetic = "", label = "", meaning = null, original = null, note = null,
        star = false, cut = false, history = emptyList(), hasCard = false,
    )
    return SessionRow(
        position = position,
        taskId = obj.optString("taskId", ""),
        practice = obj.optBoolean("practice", false),
        state = obj.optString("state", "pending"),
        answerId = obj.nonBlankText("answerId"),
        ok = obj.optNullableBoolean("ok"),
        canCorrect = obj.optBoolean("canCorrect", false),
        word = word,
    )
}

internal fun parseSessionWindow(result: JSONObject): SessionWindow {
    val session = result.optJSONObject("session")?.let { parseStudySummary(it) }
        ?: StudySummary("", "", "main", 0, 0, 0, null, false, 0)
    val rows = ArrayList<SessionRow>()
    result.optJSONArray("rows")?.let { array ->
        for (i in 0 until array.length()) {
            array.optJSONObject(i)?.let { rows += parseSessionRow(it) }
        }
    }
    return SessionWindow(
        session = session,
        rows = rows,
        offset = result.optInt("offset", 0),
        total = result.optInt("total", rows.size),
    )
}

internal fun parseDraft(result: JSONObject): DraftPreview {
    val samples = ArrayList<DraftSample>()
    result.optJSONArray("samples")?.let { array ->
        for (i in 0 until array.length()) {
            val item = array.optJSONObject(i) ?: continue
            samples += DraftSample(item.optString("word", ""), item.nonBlankText("meaning"))
        }
    }
    return DraftPreview(
        draftId = result.optString("draftId", ""),
        name = result.nonBlankText("name"),
        total = result.optInt("total", 0),
        merged = result.optInt("merged", 0),
        skipped = result.optInt("skipped", 0),
        logs = result.optInt("logs", 0),
        samples = samples,
    )
}

internal fun byteArrayToJsonArray(bytes: ByteArray): JSONArray {
    val array = JSONArray()
    for (byte in bytes) array.put(byte.toInt() and 0xFF)
    return array
}
