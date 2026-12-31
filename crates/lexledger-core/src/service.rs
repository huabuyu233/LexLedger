//! Platform-independent, versioned application API. Native adapters only transport requests.
use crate::model::Word;
use crate::{
    importers::{key_of, normalize, parse_file, parse_text},
    lexicon::{Lexicon, Reading},
    model::{stable_id, Book, Entry, Log, Personal, Progress, Settings, Snapshot, WriteBatch},
    scheduler::{due_ms, schedule},
    store::Store,
};
use chrono::Utc;
use rand::{rngs::StdRng, seq::SliceRandom, SeedableRng};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
};
use uuid::Uuid;
#[path = "cloud.rs"]
mod cloud;
#[path = "onedrive_auth.rs"]
pub mod onedrive_auth;
#[cfg(windows)]
#[path = "openssh.rs"]
mod openssh;
#[path = "profiles.rs"]
mod profiles;
#[path = "pronunciation.rs"]
mod pronunciation;
#[path = "quick.rs"]
mod quick;
#[path = "remote.rs"]
mod remote;
#[path = "sync.rs"]
mod sync;

pub const API_VERSION: u32 = 1;
const MAX_PAGE: usize = 250;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ApiError {
    pub code: &'static str,
    pub message: String,
}
type Result<T> = std::result::Result<T, ApiError>;
fn error(code: &'static str, message: impl Into<String>) -> ApiError {
    ApiError {
        code,
        message: message.into(),
    }
}
fn storage(message: String) -> ApiError {
    error("storage_error", message)
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StudyMode {
    #[default]
    Main,
    Shuffled,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    #[default]
    All,
    Starred,
    Wrong,
    Cut,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonalField {
    Note,
    Definition,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SettingsUpdate {
    pub accent: Option<String>,
    pub hour: Option<u8>,
    pub dark: Option<bool>,
    pub motion: Option<String>,
    pub shortcuts: Option<BTreeMap<String, String>>,
    pub timezone_offset_minutes: Option<i32>,
}

#[derive(Deserialize)]
#[serde(
    tag = "method",
    content = "params",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Request {
    DeleteBook {
        book_id: String,
    },
    ResetBook {
        book_id: String,
    },
    ExportBook {
        book_id: String,
    },
    GetBookIndex {
        book_id: String,
    },
    GetSessionIndex {
        session_id: String,
    },
    PrepareFile {
        name: String,
        content: Vec<u8>,
    },
    PrepareText {
        text: String,
    },
    CommitImport {
        draft_id: Uuid,
        name: String,
        #[serde(default)]
        include_anki: bool,
    },
    DiscardImport {
        draft_id: Uuid,
    },
    ListProfiles {},
    #[cfg(windows)]
    ListSshHosts {},
    CreateProfile {
        name: String,
        profile_id: Option<Uuid>,
    },
    SelectProfile {
        profile_id: Uuid,
    },
    SyncNow {
        target: remote::Target,
        profile_id: Uuid,
    },
    #[cfg(target_os = "android")]
    OnedriveStart {},
    #[cfg(target_os = "android")]
    OnedrivePoll {
        ticket: String,
    },
    #[cfg(target_os = "android")]
    OnedriveRefresh {
        target: Value,
    },
    RemoteDirectory {
        target: remote::Target,
        #[serde(default)]
        path: String,
        create: Option<String>,
    },
    CloudBackup {
        target: remote::Target,
        #[serde(default)]
        directory: String,
        interval_hours: u32,
        keep: usize,
        #[serde(default)]
        force: bool,
    },
    SyncCheck {
        target: remote::Target,
        directory: Option<String>,
        #[serde(default)]
        defer_incoming: bool,
        decision: Option<sync::Decision>,
        #[serde(default)]
        startup: bool,
        #[serde(default)]
        background: bool,
    },
    StopPronunciation {
        owner: String,
    },
    Pronunciation {
        owner: String,
        target: remote::Target,
        directory: String,
        book_id: String,
        word_id: String,
    },
    QuickBrowse {
        book_id: String,
        action: String,
    },
    ListBooks {},
    GetSettings {},
    UpdateSettings {
        changes: SettingsUpdate,
    },
    SelectBook {
        book_id: String,
    },
    QueryWords {
        book_id: String,
        #[serde(default)]
        query: String,
        #[serde(default)]
        filter: Filter,
        chapter: Option<String>,
        #[serde(default)]
        offset: usize,
        #[serde(default = "default_limit")]
        limit: usize,
    },
    PreviewText {
        text: String,
        #[serde(default)]
        extension: String,
    },
    PreviewFile {
        name: String,
        content: Vec<u8>,
    },
    ImportBook {
        name: String,
        entries: Vec<Entry>,
        #[serde(default)]
        include_anki: bool,
    },
    GetWord {
        book_id: String,
        word_id: String,
    },
    SetPersonal {
        word_key: String,
        field: PersonalField,
        value: String,
    },
    SetStar {
        book_id: String,
        word_id: String,
        starred: bool,
    },
    SetCut {
        word_key: String,
        cut: bool,
    },
    PlanStudy {
        book_id: String,
        now_ms: i64,
        timezone_offset_minutes: i32,
    },
    StartSession {
        book_id: String,
        #[serde(default)]
        mode: StudyMode,
        now_ms: i64,
        timezone_offset_minutes: i32,
        #[serde(default)]
        min_interval_days: u32,
        seed: Option<u64>,
    },
    GetSession {
        session_id: String,
    },
    GetSessionWindow {
        session_id: String,
        #[serde(default)]
        offset: usize,
        #[serde(default = "default_limit")]
        limit: usize,
    },
    Answer {
        session_id: String,
        task_id: String,
        ok: bool,
        at_ms: i64,
    },
    CorrectAnswer {
        session_id: String,
        answer_id: String,
        ok: bool,
    },
    EndSession {
        session_id: String,
    },
    ExportData {},
    BackupDatabase {
        destination: String,
    },
}
fn default_limit() -> usize {
    80
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireRequest {
    pub api_version: u32,
    #[serde(flatten)]
    pub request: Request,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WordView {
    word_id: String,
    global_id: String,
    word_key: String,
    word: String,
    chapter: String,
    number: usize,
    phonetic: String,
    label: String,
    selected: Option<Reading>,
    us: Option<Reading>,
    uk: Option<Reading>,
    meaning: Option<String>,
    original: Option<String>,
    note: Option<String>,
    wiki_title: Option<String>,
    star: bool,
    cut: bool,
    history: Vec<Log>,
    card: Option<Value>,
    anki: Vec<i64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Task {
    id: String,
    index: usize,
    practice: bool,
}
impl Task {
    fn new(index: usize, practice: bool) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            index,
            practice,
        }
    }
}
#[derive(Clone, Debug)]
struct Answer {
    task: Task,
    log: Log,
    initial_ok: bool,
    before: Option<Value>,
    graduated_before: Option<i64>,
    locked: bool,
}
struct Session {
    id: String,
    book_id: String,
    mode: StudyMode,
    queue: VecDeque<Task>,
    past: Vec<Answer>,
}
#[derive(Default)]
struct Plan {
    due: Vec<usize>,
    fresh: Vec<usize>,
    practice: Vec<usize>,
    graduated: usize,
    shuffled_due: Vec<usize>,
    shuffled_practice: Vec<usize>,
    shuffled_new: Vec<usize>,
}

pub struct Core {
    draft: Option<(Uuid, Vec<Word>)>,
    primary: std::path::PathBuf,
    profile: profiles::Profile,
    default_profile: profiles::Profile,
    store: Store,
    lexicon: Lexicon,
    data: Snapshot,
    connections: remote::Pool,
    playback: Option<pronunciation::Playback>,
    quick_index: Option<quick::QuickIndex>,
    session: Option<Session>,
}

impl Core {
    pub fn open(user_db: &Path, lexicon_db: &Path) -> Result<Self> {
        let store = Store::open(user_db).map_err(storage)?;
        Self::from_store(store, user_db, lexicon_db)
    }

    pub fn open_existing(user_db: &Path, lexicon_db: &Path) -> Result<Self> {
        let store = Store::open_existing(user_db).map_err(storage)?;
        Self::from_store(store, user_db, lexicon_db)
    }

    fn from_store(store: Store, user_db: &Path, lexicon_db: &Path) -> Result<Self> {
        let data = store.load().map_err(storage)?;
        let lexicon = Lexicon::ensure(lexicon_db).map_err(storage)?;
        let profile = profiles::init(&store, None)?;
        Ok(Self {
            draft: None,
            primary: user_db.to_owned(),
            default_profile: profile.clone(),
            profile,
            store,
            lexicon,
            data,
            connections: Default::default(),
            playback: None,
            quick_index: None,
            session: None,
        })
    }

    /// Same request envelope and result/error semantics for Tauri, Kotlin and Swift.
    pub fn call_json(&mut self, request: &str) -> String {
        Self::dispatch_json(self, request)
    }

    /// Both native bridges release the application lock for remote I/O.
    pub fn shared_json<T: AsMut<Core> + Send>(db: &std::sync::Mutex<T>, request: &str) -> String {
        Self::dispatch_json(&mut &*db, request)
    }

    fn dispatch_json(db: &mut impl Access, request: &str) -> String {
        let result = serde_json::from_str::<WireRequest>(request)
            .map_err(|_| error("invalid_request", "请求格式或参数不正确"))
            .and_then(|wire| {
                if wire.api_version != API_VERSION {
                    return Err(error("unsupported_version", "Unsupported API version"));
                }
                Self::dispatch(db, wire.request)
            });
        match result {
            Ok(value) => json!({"apiVersion":API_VERSION,"ok":true,"result":value}).to_string(),
            Err(e) => json!({"apiVersion":API_VERSION,"ok":false,"error":e}).to_string(),
        }
    }

    pub fn call(&mut self, request: Request) -> Result<Value> {
        Self::dispatch(self, request)
    }
    fn dispatch(db: &mut impl Access, request: Request) -> Result<Value> {
        match request {
            #[cfg(target_os = "android")]
            Request::OnedriveStart {} => onedrive_auth::start(),
            #[cfg(target_os = "android")]
            Request::OnedrivePoll { ticket } => onedrive_auth::poll(ticket),
            #[cfg(target_os = "android")]
            Request::OnedriveRefresh { target } => onedrive_auth::refresh(target),
            Request::SyncNow { target, profile_id } => sync::run(
                db,
                target,
                Some(profile_id),
                None,
                sync::Mode::Legacy,
                false,
            ),
            Request::SyncCheck {
                target,
                directory,
                decision,
                startup,
                background,
                defer_incoming,
            } => sync::run(
                db,
                target,
                None,
                directory,
                sync::Mode::Review {
                    decision,
                    startup,
                    background,
                },
                defer_incoming,
            ),
            Request::RemoteDirectory {
                target,
                path,
                create,
            } => cloud::browse(target, path, create),
            Request::CloudBackup {
                target,
                directory,
                interval_hours,
                keep,
                force,
            } => cloud::backup(db, target, directory, interval_hours, keep, force),
            Request::Pronunciation {
                owner,
                target,
                directory,
                book_id,
                word_id,
            } => pronunciation::play(db, owner, target, directory, book_id, word_id),
            local => db.with(|core| core.local(local)),
        }
    }

    fn local(&mut self, request: Request) -> Result<Value> {
        match request {
            Request::DeleteBook { book_id } => self.delete_book(&book_id),
            Request::ResetBook { book_id } => self.reset_book(&book_id),
            Request::ExportBook { book_id } => {
                Ok(crate::book_format::document(self.book(&book_id)?))
            }
            Request::GetBookIndex { book_id } => {
                let book = self.book(&book_id)?;
                let rows: Vec<_> = book
                    .words
                    .iter()
                    .map(|w| json!([w.id, w.entry.word, w.entry.unit, w.entry.phonetic]))
                    .collect();
                Ok(json!({"rows":rows}))
            }
            Request::GetSessionIndex { session_id } => {
                let s = self.session(&session_id)?;
                let past:Vec<_>=s.past.iter().map(|a|json!({"index":a.task.index,"practice":a.task.practice,"ok":a.log.ok,"locked":a.locked,"id":a.log.id})).collect();
                let book = self.book(&s.book_id)?;
                let fresh = s
                    .queue
                    .iter()
                    .filter(|q| {
                        !q.practice
                            && self
                                .data
                                .progress
                                .get(&(book.id.clone(), book.words[q.index].key.clone()))
                                .is_none_or(|p| p.card.is_none())
                    })
                    .count();
                Ok(json!({"id":s.id,"mode":s.mode,"fresh":fresh,"past":past,"queue":s.queue}))
            }
            Request::PrepareFile { name, content } => {
                let title = if name.to_lowercase().ends_with(".json") {
                    document_name(&content)
                } else {
                    None
                };
                let input = parse_file(&name, &content).map_err(|e| error("import_error", e))?;
                self.prepare(input.rows, input.skipped, title)
            }
            Request::PrepareText { text } => {
                let title = document_name(text.as_bytes());
                let rows = parse_text(&text, "").map_err(|e| error("import_error", e))?;
                self.prepare(rows, 0, title)
            }
            Request::CommitImport {
                draft_id,
                name,
                include_anki,
            } => {
                let (_, words) = self
                    .draft
                    .as_ref()
                    .filter(|(id, _)| *id == draft_id)
                    .ok_or_else(|| error("stale_import", "请重新预览词书"))?;
                let result = self.import_words(name, words.clone(), include_anki)?;
                self.draft = None;
                Ok(result)
            }
            Request::DiscardImport { draft_id } => {
                if self.draft.as_ref().is_some_and(|(id, _)| *id == draft_id) {
                    self.draft = None;
                }
                Ok(json!({}))
            }
            Request::ListProfiles {} => self.list_profiles(),
            #[cfg(windows)]
            Request::ListSshHosts {} => Ok(json!({"hosts": openssh::hosts()})),
            Request::CreateProfile { name, profile_id } => self.create_profile(name, profile_id),
            Request::SelectProfile { profile_id } => self.select_profile(profile_id),
            #[cfg(target_os = "android")]
            Request::OnedriveStart {}
            | Request::OnedrivePoll { .. }
            | Request::OnedriveRefresh { .. } => unreachable!("dispatched separately"),
            Request::SyncNow { .. }
            | Request::SyncCheck { .. }
            | Request::RemoteDirectory { .. }
            | Request::CloudBackup { .. } => unreachable!("dispatched separately"),
            Request::Pronunciation { .. } => unreachable!("dispatched separately"),
            Request::StopPronunciation { owner } => {
                if self.playback.as_ref().is_some_and(|p| p.owner == owner) {
                    self.playback = None;
                }
                Ok(json!({}))
            }
            Request::QuickBrowse { book_id, action } => self.quick_browse(&book_id, &action),
            Request::ListBooks {} => {
                Ok(json!({"revision":self.data.revision,"books":self.book_summaries()}))
            }
            Request::GetSettings {} => Ok(json!(self.data.prefs)),
            Request::UpdateSettings { changes } => self.update_settings(changes),
            Request::SelectBook { book_id } => {
                self.book(&book_id)?;
                let mut prefs = self.data.prefs.clone();
                prefs.active = book_id;
                self.persist(
                    WriteBatch {
                        prefs: Some(prefs),
                        ..Default::default()
                    },
                    now(),
                )?;
                self.session = None;
                Ok(json!(self.data.prefs))
            }
            Request::QueryWords {
                book_id,
                query,
                filter,
                chapter,
                offset,
                limit,
            } => self.query_words(&book_id, &query, filter, chapter.as_deref(), offset, limit),
            Request::PreviewText { text, extension } => {
                let entries =
                    parse_text(&text, &extension).map_err(|e| error("import_error", e))?;
                Ok(json!({"rows":entries,"skipped":0}))
            }
            Request::PreviewFile { name, content } => Ok(json!(
                parse_file(&name, &content).map_err(|e| error("import_error", e))?
            )),
            Request::ImportBook {
                name,
                entries,
                include_anki,
            } => self.import(name, entries, include_anki),
            Request::GetWord { book_id, word_id } => {
                let book = self.book(&book_id)?;
                let i = self.word_index(book, &word_id)?;
                Ok(json!(self.view(book, i)?))
            }
            Request::SetPersonal {
                word_key,
                field,
                value,
            } => self.set_personal(word_key, field, value),
            Request::SetStar {
                book_id,
                word_id,
                starred,
            } => self.set_star(book_id, word_id, starred),
            Request::SetCut { word_key, cut } => self.set_cut(word_key, cut),
            Request::PlanStudy {
                book_id,
                now_ms,
                timezone_offset_minutes,
            } => {
                let book = self.book(&book_id)?;
                let plan = self.plan(book, now_ms, timezone_offset_minutes)?;
                Ok(json!({
                    "due": plan.due.len(),
                    "fresh": plan.fresh.len(),
                    "practice": plan.practice.len(),
                    "graduated": plan.graduated,
                    "shuffledDue": plan.shuffled_due.len(),
                    "shuffledPractice": plan.shuffled_practice.len(),
                    "shuffledNew": plan.shuffled_new.len()
                }))
            }
            Request::StartSession {
                book_id,
                mode,
                now_ms,
                timezone_offset_minutes,
                min_interval_days,
                seed,
            } => self.start(
                book_id,
                mode,
                now_ms,
                timezone_offset_minutes,
                min_interval_days,
                seed,
            ),
            Request::GetSession { session_id } => Ok(self.summary(self.session(&session_id)?)),
            Request::GetSessionWindow {
                session_id,
                offset,
                limit,
            } => self.window(&session_id, offset, limit),
            Request::Answer {
                session_id,
                task_id,
                ok,
                at_ms,
            } => self.answer(&session_id, &task_id, ok, at_ms),
            Request::CorrectAnswer {
                session_id,
                answer_id,
                ok,
            } => self.correct(&session_id, &answer_id, ok),
            Request::EndSession { session_id } => {
                self.session(&session_id)?;
                self.session = None;
                Ok(json!({"ended":true}))
            }
            Request::ExportData {} => Ok(json!({
                "version":2,"settings":self.data.prefs,"books":self.data.books,
                "personal":self.data.personal,
                "progress": self.data.progress.iter().map(|((book,key),state)| json!({"bookId":book,"wordKey":key,"state":state})).collect::<Vec<_>>()
            })),
            Request::BackupDatabase { destination } => {
                self.store
                    .copy_to(Path::new(&destination))
                    .map_err(storage)?;
                Ok(json!({"destination":destination}))
            }
        }
    }

    fn persist(&mut self, batch: WriteBatch, at: i64) -> Result<()> {
        let revision = self
            .store
            .save(self.data.revision, &batch, at)
            .map_err(storage)?;
        if let Some(prefs) = batch.prefs {
            self.data.prefs = prefs;
        }
        for book in batch.books {
            self.data.books.insert(0, book);
        }
        for (key, personal) in batch.personal {
            self.data.personal.insert(key, personal);
        }
        for (book, key, progress) in batch.progress {
            self.data.progress.insert((book, key), progress);
        }
        for id in batch.delete_books {
            self.data.books.retain(|book| book.id != id);
            self.data.progress.retain(|(book, _), _| book != &id);
        }
        for id in batch.reset_progress {
            self.data.progress.retain(|(book, _), _| book != &id);
        }
        self.data.revision = revision;
        Ok(())
    }

    fn delete_book(&mut self, book_id: &str) -> Result<Value> {
        let book = self.book(book_id)?;
        let name = book.name.clone();
        let mut prefs = self.data.prefs.clone();
        prefs.order.retain(|id| id != book_id);
        prefs.quick_positions.remove(book_id);
        if prefs.active == book_id {
            prefs.active = prefs
                .order
                .iter()
                .find(|id| self.data.books.iter().any(|book| &book.id == *id))
                .cloned()
                .or_else(|| {
                    self.data
                        .books
                        .iter()
                        .find(|book| book.id != book_id)
                        .map(|book| book.id.clone())
                })
                .unwrap_or_default();
        }
        self.persist(
            WriteBatch {
                prefs: Some(prefs),
                delete_books: vec![book_id.to_owned()],
                ..Default::default()
            },
            now(),
        )?;
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.book_id == book_id)
        {
            self.session = None;
        }
        Ok(json!({"bookId": book_id, "name": name, "deleted": true}))
    }

    fn reset_book(&mut self, book_id: &str) -> Result<Value> {
        let book = self.book(book_id)?;
        let name = book.name.clone();
        let word_count = book.words.len();
        let mut prefs = self.data.prefs.clone();
        prefs.quick_positions.remove(book_id);
        self.persist(
            WriteBatch {
                prefs: Some(prefs),
                reset_progress: vec![book_id.to_owned()],
                ..Default::default()
            },
            now(),
        )?;
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.book_id == book_id)
        {
            self.session = None;
        }
        Ok(json!({
            "bookId": book_id, "name": name, "wordCount": word_count, "reset": true
        }))
    }

    fn book(&self, id: &str) -> Result<&Book> {
        self.data
            .books
            .iter()
            .find(|b| b.id == id)
            .ok_or_else(|| error("not_found", "词书不存在"))
    }
    fn word_index(&self, book: &Book, id: &str) -> Result<usize> {
        book.words
            .iter()
            .position(|w| w.id == id)
            .ok_or_else(|| error("not_found", "词条不存在"))
    }
    fn progress(&self, book: &str, key: &str) -> Progress {
        self.data
            .progress
            .get(&(book.to_owned(), key.to_owned()))
            .cloned()
            .unwrap_or_default()
    }
    fn personal(&self, key: &str) -> Personal {
        self.data.personal.get(key).cloned().unwrap_or_default()
    }
    fn has_word(&self, key: &str) -> bool {
        self.data
            .books
            .iter()
            .any(|b| b.words.iter().any(|w| w.key == key))
    }

    fn book_summaries(&self) -> Vec<Value> {
        self.data.books.iter().map(|book| {
            let mut chapters = Vec::<String>::new();
            for word in &book.words {
                let unit = word.entry.unit.clone().unwrap_or_default();
                if !chapters.contains(&unit) { chapters.push(unit); }
            }
            json!({"id":book.id,"name":book.name,"wordCount":book.words.len(),"chapters":chapters})
        }).collect()
    }

    fn prepare(
        &mut self,
        entries: Vec<Entry>,
        skipped: usize,
        title: Option<String>,
    ) -> Result<Value> {
        let count = entries.len();
        let words = normalize(entries);
        let mut samples = Vec::new();
        for w in words.iter().take(3) {
            let meaning = match &w.entry.meaning {
                Some(v) if !v.trim().is_empty() => Some(v.clone()),
                _ => self.lexicon.lookup(&w.key).map_err(storage)?.meaning,
            };
            samples.push(json!({"word":w.entry.word,"meaning":meaning}));
        }
        let logs: usize = words
            .iter()
            .filter_map(|w| w.entry.anki.as_ref())
            .map(Vec::len)
            .sum();
        let id = Uuid::new_v4();
        let result = json!({"draftId":id,"name":title,"total":words.len(),"merged":count-words.len(),"skipped":skipped,"logs":logs,"samples":samples});
        self.draft = Some((id, words));
        Ok(result)
    }
    fn import(&mut self, name: String, entries: Vec<Entry>, include_anki: bool) -> Result<Value> {
        self.import_words(name, normalize(entries), include_anki)
    }
    fn import_words(
        &mut self,
        name: String,
        mut words: Vec<Word>,
        include_anki: bool,
    ) -> Result<Value> {
        if words.is_empty() {
            return Err(error("empty_book", "没有可导入的词条"));
        }
        let id = Uuid::new_v4().to_string();
        let mut personal = Vec::new();
        for word in &mut words {
            if !include_anki {
                word.entry.anki = None;
            }
            word.id = stable_id("membership", &format!("{id}/{}", word.key));
            let mut p = self.personal(&word.key);
            if p.note.is_none() {
                if let Some(note) = word.entry.note.take().filter(|n| !n.is_empty()) {
                    p.note = Some(note);
                    personal.push((word.key.clone(), p));
                }
            }
            // The personal record is the only source of mnemonics, even after clearing one.
            word.entry.note = None;
        }
        let name = if name.trim().is_empty() {
            "未命名词书".to_owned()
        } else {
            name.trim().to_owned()
        };
        let count = words.len();
        let mut prefs = self.data.prefs.clone();
        prefs.active = id.clone();
        prefs.order.insert(0, id.clone());
        let book = Book {
            id: id.clone(),
            name,
            words,
        };
        self.persist(
            WriteBatch {
                prefs: Some(prefs),
                books: vec![book],
                personal,
                ..Default::default()
            },
            now(),
        )?;
        self.session = None;
        Ok(json!({"bookId":id,"wordCount":count,"revision":self.data.revision}))
    }

    fn view(&self, book: &Book, i: usize) -> Result<WordView> {
        let w = &book.words[i];
        let p = self.personal(&w.key);
        let progress = self.progress(&book.id, &w.key);
        let fallback = self.lexicon.lookup(&w.key).map_err(storage)?;
        let reading = |ipa: &Option<String>| {
            ipa.as_ref().filter(|v| !v.is_empty()).map(|v| Reading {
                ipa: v.clone(),
                source: "book".into(),
            })
        };
        let book_reading = reading(&w.entry.phonetic);
        let us = reading(&w.entry.us).or(fallback.us);
        let uk = reading(&w.entry.uk).or(fallback.uk);
        let mut selected_accent = if self.data.prefs.accent == "uk" {
            uk.clone()
        } else {
            us.clone()
        };
        // An unlabelled book transcription is not a US/UK pair.
        if book_reading.is_some() && !selected_accent.as_ref().is_some_and(|r| r.source == "book") {
            selected_accent = None;
        }
        let neutral = book_reading.or(fallback.neutral);
        let label = if let Some(r) = &selected_accent {
            let name = if self.data.prefs.accent == "uk" {
                "英"
            } else {
                "美"
            };
            if r.source == "rule" {
                format!("{name}·估")
            } else {
                name.to_owned()
            }
        } else if let Some(r) = &neutral {
            if r.source == "book" {
                "原".into()
            } else {
                "通用".into()
            }
        } else {
            String::new()
        };
        let selected = selected_accent.or(neutral);
        let original = w
            .entry
            .meaning
            .clone()
            .filter(|v| !v.is_empty())
            .or(fallback.meaning)
            .unwrap_or_default();
        let meaning = p
            .definition
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| original.clone());
        Ok(WordView {
            word_id: w.id.clone(),
            global_id: stable_id("global-word", &w.key),
            word_key: w.key.clone(),
            word: w.entry.word.clone(),
            chapter: w.entry.unit.clone().unwrap_or_default(),
            number: i + 1,
            phonetic: selected
                .as_ref()
                .map(|r| r.ipa.split('、').next().unwrap_or_default().to_owned())
                .unwrap_or_default(),
            label,
            selected,
            us,
            uk,
            meaning: Some(meaning),
            original: Some(original),
            note: Some(p.note.unwrap_or_default()),
            wiki_title: fallback.wiki_title,
            star: progress.star,
            cut: p.cut,
            history: progress.history,
            card: progress.card,
            anki: w.entry.anki.clone().unwrap_or_default(),
        })
    }
    fn query_words(
        &self,
        id: &str,
        query: &str,
        filter: Filter,
        chapter: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Value> {
        let book = self.book(id)?;
        let query = query.trim().to_lowercase();
        let mut total = 0usize;
        let mut rows = Vec::new();
        for (i, word) in book.words.iter().enumerate() {
            if chapter.is_some_and(|u| word.entry.unit.as_deref() != Some(u)) {
                continue;
            }
            let personal = self.personal(&word.key);
            let progress = self.progress(id, &word.key);
            let matched = match filter {
                Filter::All => true,
                Filter::Starred => progress.star,
                Filter::Wrong => progress.history.iter().any(|h| !h.ok),
                Filter::Cut => personal.cut,
            };
            if !matched {
                continue;
            }
            let mut view = None;
            if !query.is_empty() {
                let row = self.view(book, i)?;
                let haystack = format!(
                    "{} {} {}",
                    row.word,
                    row.meaning.as_deref().unwrap_or_default(),
                    row.note.as_deref().unwrap_or_default()
                )
                .to_lowercase();
                if !haystack.contains(&query) {
                    continue;
                }
                view = Some(row);
            }
            if total >= offset && rows.len() < limit.min(MAX_PAGE) {
                rows.push(if let Some(row) = view {
                    row
                } else {
                    self.view(book, i)?
                });
            }
            total += 1;
        }
        Ok(json!({"rows":rows,"offset":offset,"total":total,"revision":self.data.revision}))
    }
    fn set_personal(&mut self, key: String, field: PersonalField, value: String) -> Result<Value> {
        let key = key_of(&key);
        if !self.has_word(&key) {
            return Err(error("not_found", "词条不存在"));
        }
        let mut p = self.personal(&key);
        match field {
            PersonalField::Note => p.note = Some(value),
            PersonalField::Definition => p.definition = Some(value),
        }
        self.persist(
            WriteBatch {
                personal: vec![(key, p.clone())],
                ..Default::default()
            },
            now(),
        )?;
        Ok(json!(p))
    }
    fn set_star(&mut self, book_id: String, word_id: String, starred: bool) -> Result<Value> {
        let book = self.book(&book_id)?;
        let key = book.words[self.word_index(book, &word_id)?].key.clone();
        let mut p = self.progress(&book_id, &key);
        p.star = starred;
        self.persist(
            WriteBatch {
                progress: vec![(book_id, key, p)],
                ..Default::default()
            },
            now(),
        )?;
        Ok(json!({"starred":starred}))
    }
    fn set_cut(&mut self, key: String, cut: bool) -> Result<Value> {
        let key = key_of(&key);
        if !self.has_word(&key) {
            return Err(error("not_found", "词条不存在"));
        }
        let mut personal = self.personal(&key);
        if personal.cut == cut {
            return Ok(json!({"cut":cut}));
        }
        personal.cut = cut;
        let mut batch = WriteBatch {
            personal: vec![(key.clone(), personal)],
            ..Default::default()
        };
        for book in &self.data.books {
            if let Some(mut p) = self
                .data
                .progress
                .get(&(book.id.clone(), key.clone()))
                .cloned()
            {
                p.retry = None;
                p.shuffled_retry = None;
                if !cut {
                    p.card = None;
                    p.shuffled_card = None;
                    p.graduated_at = None;
                }
                batch.progress.push((book.id.clone(), key.clone(), p));
            }
        }
        self.persist(batch, now())?;
        if let Some(s) = &mut self.session {
            let book = self.data.books.iter().find(|b| b.id == s.book_id).unwrap();
            s.queue.retain(|t| book.words[t.index].key != key);
            for a in &mut s.past {
                if book.words[a.task.index].key == key {
                    a.locked = true;
                }
            }
        }
        Ok(json!({"cut":cut}))
    }
    fn update_settings(&mut self, changes: SettingsUpdate) -> Result<Value> {
        let mut p = self.data.prefs.clone();
        if let Some(v) = changes.accent {
            if v != "us" && v != "uk" {
                return Err(error("invalid_request", "音标偏好无效"));
            }
            p.accent = v;
        }
        if let Some(v) = changes.hour {
            if v > 23 {
                return Err(error("invalid_request", "换日时间无效"));
            }
            p.hour = v;
        }
        if let Some(v) = changes.dark {
            p.dark = v;
        }
        if let Some(v) = changes.motion {
            if !["on", "off", "system"].contains(&v.as_str()) {
                return Err(error("invalid_request", "动画设置无效"));
            }
            p.motion = v;
        }
        if let Some(v) = changes.shortcuts {
            let required = Settings::default().shortcuts;
            let valid = v.len() == required.len()
                && required.keys().all(|k| v.contains_key(k))
                && v.values().all(|s| {
                    s.len() == 1
                        && s.bytes()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                })
                && v.values().collect::<std::collections::HashSet<_>>().len() == v.len();
            if !valid {
                return Err(error("invalid_request", "快捷键无效或重复"));
            }
            p.shortcuts = v;
        }
        if let Some(v) = changes.timezone_offset_minutes {
            validate_offset(v)?;
            p.timezone_offset_minutes = Some(v);
        }
        self.persist(
            WriteBatch {
                prefs: Some(p),
                ..Default::default()
            },
            now(),
        )?;
        Ok(json!(self.data.prefs))
    }

    fn plan(&self, book: &Book, at: i64, offset: i32) -> Result<Plan> {
        validate_offset(offset)?;
        let offset = self.data.prefs.timezone_offset_minutes.unwrap_or(offset);
        let today = study_day(at, offset, self.data.prefs.hour);
        let mut plan = Plan::default();
        let empty = Progress::default();
        for (i, w) in book.words.iter().enumerate() {
            if self.data.personal.get(&w.key).is_some_and(|p| p.cut) {
                continue;
            }
            let p = self
                .data
                .progress
                .get(&(book.id.clone(), w.key.clone()))
                .unwrap_or(&empty);
            if let Some(card) = &p.card {
                let due = due_ms(card).map_err(|e| error("invalid_card", e))?;
                if study_day(due, offset, self.data.prefs.hour) <= today {
                    plan.due.push(i);
                } else if p.retry.is_some() {
                    plan.practice.push(i);
                }
            } else {
                plan.fresh.push(i);
            }
            if is_graduated(p) {
                plan.graduated += 1;
                if let Some(card) = &p.shuffled_card {
                    let due = due_ms(card).map_err(|e| error("invalid_card", e))?;
                    if study_day(due, offset, self.data.prefs.hour) <= today {
                        plan.shuffled_due.push(i);
                    } else if p.shuffled_retry.is_some() {
                        plan.shuffled_practice.push(i);
                    }
                } else {
                    plan.shuffled_new.push(i);
                }
            }
        }
        Ok(plan)
    }
    fn start(
        &mut self,
        book_id: String,
        mode: StudyMode,
        at: i64,
        offset: i32,
        _min_interval_days: u32,
        seed: Option<u64>,
    ) -> Result<Value> {
        let book = self.book(&book_id)?;
        validate_offset(offset)?;
        let tasks = if mode == StudyMode::Main {
            let plan = self.plan(book, at, offset)?;
            plan.due
                .into_iter()
                .map(|i| Task::new(i, false))
                .chain(plan.practice.into_iter().map(|i| Task::new(i, true)))
                .chain(plan.fresh.into_iter().map(|i| Task::new(i, false)))
                .collect()
        } else {
            // Shuffled review only covers graduated words. Each word has its
            // own shuffled_card/shuffled_history/shuffled_retry track, so
            // these answers never move the ordered FSRS card.
            let plan = self.plan(book, at, offset)?;
            let mut tasks: Vec<Task> = plan
                .shuffled_due
                .into_iter()
                .map(|i| Task::new(i, false))
                .chain(
                    plan.shuffled_practice
                        .into_iter()
                        .map(|i| Task::new(i, true)),
                )
                .chain(plan.shuffled_new.into_iter().map(|i| Task::new(i, false)))
                .collect();
            let mut rng = StdRng::seed_from_u64(seed.unwrap_or_else(rand::random));
            tasks.shuffle(&mut rng);
            tasks
        };
        let mut prefs = self.data.prefs.clone();
        prefs.active = book_id.clone();
        self.persist(
            WriteBatch {
                prefs: Some(prefs),
                ..Default::default()
            },
            at,
        )?;
        self.session = Some(Session {
            id: Uuid::new_v4().to_string(),
            book_id,
            mode,
            queue: tasks.into(),
            past: Vec::new(),
        });
        Ok(self.summary(self.session.as_ref().unwrap()))
    }
    fn session(&self, id: &str) -> Result<&Session> {
        self.session
            .as_ref()
            .filter(|s| s.id == id)
            .ok_or_else(|| error("stale_session", "背诵会话已结束或已改变"))
    }
    fn summary(&self, s: &Session) -> Value {
        json!({"id":s.id,"bookId":s.book_id,"mode":s.mode,"completed":s.past.len(),"remaining":s.queue.len(),
            "total":s.past.len()+s.queue.len(),"currentTaskId":s.queue.front().map(|t|&t.id),
            "canMarkPreviousWrong":s.past.last().is_some_and(|a| a.log.ok&&!a.locked),"revision":self.data.revision})
    }
    fn window(&self, id: &str, offset: usize, limit: usize) -> Result<Value> {
        let s = self.session(id)?;
        let book = self.book(&s.book_id)?;
        let total = s.past.len() + s.queue.len();
        let mut rows = Vec::new();
        for pos in offset..total.min(offset.saturating_add(limit.min(MAX_PAGE))) {
            let answer = s.past.get(pos);
            let task = if let Some(a) = answer {
                &a.task
            } else {
                &s.queue[pos - s.past.len()]
            };
            let mut row = self.view(book, task.index)?;
            if answer.is_none() {
                row.meaning = None;
                row.original = None;
                row.note = None;
                row.history.clear();
                row.anki.clear();
            }
            rows.push(json!({"position":pos,"taskId":task.id,"practice":task.practice,
                "state":if answer.is_some() {"answered"} else if pos==s.past.len(){"active"} else {"pending"},
                "answerId":answer.map(|a|&a.log.id),"ok":answer.map(|a|a.log.ok),
                "canCorrect":answer.is_some_and(|a|!a.locked),"word":row}));
        }
        Ok(json!({"session":self.summary(s),"rows":rows,"offset":offset,"total":total}))
    }
    fn answer(&mut self, session_id: &str, task_id: &str, ok: bool, at: i64) -> Result<Value> {
        let s = self.session(session_id)?;
        if let Some(answer) = s.past.iter().find(|a| a.task.id == task_id) {
            if answer.initial_ok != ok {
                return Err(error("answer_conflict", "该题已经作答"));
            }
            return Ok(self.summary(s));
        }
        let task = s
            .queue
            .front()
            .filter(|t| t.id == task_id)
            .cloned()
            .ok_or_else(|| error("stale_task", "该题不再是当前单词"))?;
        let book_id = s.book_id.clone();
        let mode = s.mode;
        let key = self.book(&book_id)?.words[task.index].key.clone();
        let mut p = self.progress(&book_id, &key);
        let graduated_before = p.graduated_at;
        let before = if mode == StudyMode::Shuffled {
            p.shuffled_card.clone()
        } else {
            p.card.clone()
        };
        let log = Log {
            id: task.id.clone(),
            ok,
            at,
            practice: task.practice,
        };
        let retry = if mode == StudyMode::Shuffled {
            // Shuffled review uses its own card/history/retry track only. The
            // ordered track stays untouched.
            p.shuffled_history.push(log.clone());
            p.shuffled_retry = None;
            if !task.practice {
                p.shuffled_card = Some(
                    schedule(before.as_ref(), at, ok).map_err(|e| error("schedule_error", e))?,
                );
                if !ok {
                    p.shuffled_retry = Some(at);
                }
            }
            p.shuffled_retry.is_some() && !task.practice
        } else {
            p.history.push(log.clone());
            p.retry = None;
            if !task.practice {
                let card =
                    schedule(before.as_ref(), at, ok).map_err(|e| error("schedule_error", e))?;
                if card_scheduled_days(Some(&card)) >= GRADUATION_INTERVAL_DAYS
                    && p.graduated_at.is_none()
                {
                    p.graduated_at = Some(at);
                }
                p.card = Some(card);
                if !ok {
                    p.retry = Some(at);
                }
            }
            p.retry.is_some() && !task.practice
        };
        self.persist(
            WriteBatch {
                progress: vec![(book_id, key, p)],
                ..Default::default()
            },
            at,
        )?;
        let s = self.session.as_mut().unwrap();
        s.queue.pop_front();
        if retry {
            s.queue
                .insert(3.min(s.queue.len()), Task::new(task.index, true));
        }
        s.past.push(Answer {
            task,
            log,
            initial_ok: ok,
            before,
            graduated_before,
            locked: false,
        });
        Ok(self.summary(self.session.as_ref().unwrap()))
    }
    fn correct(&mut self, session_id: &str, answer_id: &str, ok: bool) -> Result<Value> {
        let s = self.session(session_id)?;
        let (index, a) = s
            .past
            .iter()
            .enumerate()
            .find(|(_, a)| a.log.id == answer_id)
            .ok_or_else(|| error("not_found", "作答记录不存在"))?;
        if a.locked {
            return Err(error("locked_answer", "该作答已不能改判"));
        }
        if a.log.ok == ok {
            return Ok(self.summary(s));
        }
        let a = a.clone();
        let book_id = s.book_id.clone();
        let mode = s.mode;
        let key = self.book(&book_id)?.words[a.task.index].key.clone();
        let mut p = self.progress(&book_id, &key);
        let retry = if mode == StudyMode::Shuffled {
            let log_index = p
                .shuffled_history
                .iter()
                .position(|l| l.id == answer_id)
                .ok_or_else(|| error("invalid_state", "作答历史已缺失"))?;
            p.shuffled_history[log_index].ok = ok;
            if !a.task.practice {
                p.shuffled_card = Some(
                    schedule(a.before.as_ref(), a.log.at, ok)
                        .map_err(|e| error("schedule_error", e))?,
                );
                p.shuffled_retry = if ok || p.shuffled_history.len() > log_index + 1 {
                    None
                } else {
                    Some(a.log.at)
                };
            }
            p.shuffled_retry.is_some() && !a.task.practice
        } else {
            let log_index = p
                .history
                .iter()
                .position(|l| l.id == answer_id)
                .ok_or_else(|| error("invalid_state", "作答历史已缺失"))?;
            p.history[log_index].ok = ok;
            if !a.task.practice {
                let card = schedule(a.before.as_ref(), a.log.at, ok)
                    .map_err(|e| error("schedule_error", e))?;
                // Re-evaluate the original answer, including its first graduation.
                p.graduated_at = a.graduated_before;
                if card_scheduled_days(Some(&card)) >= GRADUATION_INTERVAL_DAYS
                    && p.graduated_at.is_none()
                {
                    p.graduated_at = Some(a.log.at);
                }
                p.card = Some(card);
                p.retry = if ok || p.history.len() > log_index + 1 {
                    None
                } else {
                    Some(a.log.at)
                };
            }
            p.retry.is_some() && !a.task.practice
        };
        self.persist(
            WriteBatch {
                progress: vec![(book_id, key, p)],
                ..Default::default()
            },
            now(),
        )?;
        let s = self.session.as_mut().unwrap();
        if !a.task.practice {
            s.queue.retain(|t| t.index != a.task.index);
            if retry {
                let since = s.past.len() - 1 - index;
                s.queue.insert(
                    3usize.saturating_sub(since).min(s.queue.len()),
                    Task::new(a.task.index, true),
                );
            }
        }
        s.past[index].log.ok = ok;
        Ok(self.summary(self.session.as_ref().unwrap()))
    }
}

/// A word graduates from ordered study (毕业单词) once its ordered FSRS card
/// schedules the next review at least this many days later.
const GRADUATION_INTERVAL_DAYS: f64 = 7.0;

fn card_scheduled_days(card: Option<&Value>) -> f64 {
    card.and_then(|c| c.get("scheduled_days"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

fn is_graduated(p: &Progress) -> bool {
    p.graduated_at.is_some() || card_scheduled_days(p.card.as_ref()) >= GRADUATION_INTERVAL_DAYS
}

fn document_name(content: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(content)
        .ok()?
        .trim_start_matches('\u{feff}')
        .trim_start();
    if !text.starts_with('{') {
        return None;
    }
    #[derive(Deserialize)]
    struct Header {
        format: String,
        name: String,
    }
    let header: Header = serde_json::from_str(text).ok()?;
    (header.format == crate::book_format::FORMAT).then_some(header.name)
}

fn now() -> i64 {
    Utc::now().timestamp_millis()
}
fn validate_offset(offset: i32) -> Result<()> {
    if !(-840..=840).contains(&offset) {
        Err(error("invalid_request", "时区偏移无效"))
    } else {
        Ok(())
    }
}
fn study_day(at: i64, offset: i32, hour: u8) -> i64 {
    at.saturating_add(offset as i64 * 60_000)
        .saturating_sub(hour as i64 * 3_600_000)
        .div_euclid(86_400_000)
}
trait Access: Send {
    fn with<T>(&mut self, op: impl FnOnce(&mut Core) -> Result<T>) -> Result<T>;
}
impl Access for Core {
    fn with<T>(&mut self, op: impl FnOnce(&mut Core) -> Result<T>) -> Result<T> {
        op(self)
    }
}
impl AsMut<Core> for Core {
    fn as_mut(&mut self) -> &mut Self {
        self
    }
}
impl<D: AsMut<Core> + Send> Access for &std::sync::Mutex<D> {
    fn with<T>(&mut self, op: impl FnOnce(&mut Core) -> Result<T>) -> Result<T> {
        let mut guard = self
            .lock()
            .map_err(|_| storage("本机词库暂不可用".into()))?;
        op(guard.as_mut())
    }
}
