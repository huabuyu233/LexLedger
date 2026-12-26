use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub word: String,
    pub meaning: Option<String>,
    pub phonetic: Option<String>,
    pub us: Option<String>,
    pub uk: Option<String>,
    pub note: Option<String>,
    pub unit: Option<String>,
    pub anki: Option<Vec<i64>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    #[serde(flatten)]
    pub entry: Entry,
    pub key: String,
    #[serde(default)]
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Book {
    pub id: String,
    pub name: String,
    pub words: Vec<Word>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personal {
    pub definition: Option<String>,
    pub note: Option<String>,
    pub cut: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Log {
    #[serde(default)]
    pub id: String,
    pub ok: bool,
    pub at: i64,
    pub practice: bool,
}

/// Preserve the serialized FSRS card across algorithm and storage migrations.
///
/// `card` / `history` / `retry` belong to the ordered (正序) track. The
/// `shuffled_*` fields are an independent FSRS track for graduated words so
/// that shuffled review never moves the ordered schedule.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Progress {
    pub star: bool,
    pub card: Option<Value>,
    pub history: Vec<Log>,
    pub retry: Option<i64>,
    pub shuffled_card: Option<Value>,
    pub shuffled_history: Vec<Log>,
    pub shuffled_retry: Option<i64>,
    pub graduated_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub active: String,
    pub dark: bool,
    pub motion: String,
    pub accent: String,
    pub hour: u8,
    pub shortcuts: BTreeMap<String, String>,
    pub order: Vec<String>,
    pub quick_positions: BTreeMap<String, String>,
    /// Optional fixed learning timezone offset, minutes east of UTC.
    pub timezone_offset_minutes: Option<i32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            active: String::new(),
            dark: false,
            motion: "on".into(),
            accent: "us".into(),
            hour: 4,
            shortcuts: [
                ("wrong", "Q"),
                ("previous", "W"),
                ("right", "E"),
                ("star", "S"),
                ("note", "N"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
            order: Vec::new(),
            quick_positions: BTreeMap::new(),
            timezone_offset_minutes: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub revision: i64,
    pub prefs: Settings,
    pub books: Vec<Book>,
    pub personal: HashMap<String, Personal>,
    pub progress: HashMap<(String, String), Progress>,
}

#[derive(Clone, Debug, Default)]
pub struct WriteBatch {
    pub prefs: Option<Settings>,
    pub books: Vec<Book>,
    pub delete_books: Vec<String>,
    pub reset_progress: Vec<String>,
    /// Explicit per-word study resets received from sync, keyed by (book, word).
    pub reset_reviews: std::collections::HashSet<(String, String)>,
    pub personal: Vec<(String, Personal)>,
    pub progress: Vec<(String, String, Progress)>,
}

pub fn stable_id(namespace: &str, key: &str) -> String {
    uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_URL,
        format!("lexledger/{namespace}/{key}").as_bytes(),
    )
    .to_string()
}
