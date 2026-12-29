//! A separate, read-only SQLite lexicon generated from the licensed bundled tables.
use flate2::read::GzDecoder;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
};
use unicode_normalization::UnicodeNormalization;

const SCHEMA_VERSION: i64 = 1;
const APPLICATION_ID: i64 = 0x4c4c4558;
const STARTER: &str = include_str!("../../../src/lexicon.txt");
const PHONE_DATA: &[u8] = include_bytes!("../../../lexicons/phonetics.tsv.gz");
const WIKI_DATA: &[u8] = include_bytes!("../../../lexicons/wiktionary.tsv.gz");
const NOTICE: &str = include_str!("../../../lexicons/NOTICE.txt");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub ipa: String,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lookup {
    pub us: Option<Reading>,
    pub uk: Option<Reading>,
    pub meaning: Option<String>,
    pub wiki_title: Option<String>,
    pub neutral: Option<Reading>,
}

pub struct Lexicon {
    connection: Connection,
}

fn error(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn open_readonly(path: &Path) -> Result<Connection, String> {
    let connection =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(error)?;
    connection
        .execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")
        .map_err(error)?;
    Ok(connection)
}

fn metadata(connection: &Connection) -> Result<(i64, i64), String> {
    let app_id = connection
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .map_err(error)?;
    let version = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(error)?;
    Ok((app_id, version))
}

impl Lexicon {
    /// Only opens a LexLedger lexicon of the supported version. Never silently opens a user DB.
    pub fn open(path: &Path) -> Result<Self, String> {
        let connection = open_readonly(path)?;
        if metadata(&connection)? != (APPLICATION_ID, SCHEMA_VERSION) {
            return Err("内置词库格式或版本不匹配。".into());
        }
        for statement in [
            "SELECT neutral, meaning FROM starter WHERE key=?1",
            "SELECT us, uk, us_source, uk_source FROM phonetics WHERE key=?1",
            "SELECT title, us, uk, meaning FROM wiktionary WHERE title=?1",
        ] {
            connection.prepare(statement).map_err(error)?;
        }
        Ok(Self { connection })
    }

    /// Creates the official read-only lexicon atomically beside its intended location.
    /// Existing unrelated files and lexicons from newer versions are never overwritten.
    pub fn ensure(path: &Path) -> Result<Self, String> {
        let replace = if path.exists() {
            let old = open_readonly(path)?;
            let (id, version) = metadata(&old)?;
            if id != APPLICATION_ID {
                return Err("目标文件不是 LexLedger 内置词库。".into());
            }
            if version == SCHEMA_VERSION {
                drop(old);
                return Self::open(path);
            }
            if version > SCHEMA_VERSION {
                return Err("内置词库版本高于当前应用，请升级应用。".into());
            }
            true
        } else {
            false
        };
        let parent = path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(error)?;
        let temp = tempfile::NamedTempFile::new_in(parent).map_err(error)?;
        build_database(temp.path())?;
        temp.as_file().sync_all().map_err(error)?;
        if replace {
            temp.persist(path).map_err(error)?;
        } else if let Err(err) = temp.persist_noclobber(path) {
            // Another process may have finished creating the same asset.
            if err.error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(error(err));
            }
        }
        Self::open(path)
    }

    /// Distinct, case-sensitive keys from all bundled sources for offline index builders.
    pub fn headwords(&self) -> Result<Vec<String>, String> {
        let mut stmt = self.connection.prepare(
            "SELECT key FROM phonetics UNION SELECT title FROM wiktionary UNION SELECT key FROM starter"
        ).map_err(error)?;
        let rows = stmt.query_map([], |row| row.get(0)).map_err(error)?;
        rows.collect::<Result<_, _>>().map_err(error)
    }

    pub(crate) fn contains_exact(&self, word: &str) -> rusqlite::Result<bool> {
        self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM phonetics WHERE key=?1)
                 OR EXISTS(SELECT 1 FROM wiktionary WHERE title=?1)
                 OR EXISTS(SELECT 1 FROM starter WHERE key=?1)",
            [word],
            |r| r.get(0),
        )
    }

    pub fn lookup(&self, word: &str) -> Result<Lookup, String> {
        let key = lookup_key(word);
        let lower = key.to_lowercase();
        let starter: Option<(String, String)> = self
            .connection
            .query_row(
                "SELECT neutral, meaning FROM starter
                 WHERE key IN (?1, ?2) ORDER BY (key=?1) DESC LIMIT 1",
                params![&key, &lower],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(error)?;
        let phones: (String, String, String, String) = self
            .connection
            .query_row(
                "SELECT us, uk, us_source, uk_source FROM phonetics
                 WHERE key IN (?1, ?2) ORDER BY (key=?1) DESC LIMIT 1",
                params![&key, &lower],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(error)?
            .unwrap_or_default();
        let wiki: (String, String, String, String) = self
            .connection
            .query_row(
                "SELECT title, us, uk, meaning FROM wiktionary
                 WHERE title IN (?1, ?2) ORDER BY (title=?1) DESC LIMIT 1",
                params![&key, &lower],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(error)?
            .unwrap_or_default();
        let (neutral, meaning) = starter.unwrap_or_default();
        Ok(Lookup {
            us: choose_reading(&phones.0, &phones.2, &wiki.1),
            uk: choose_reading(&phones.1, &phones.3, &wiki.2),
            meaning: nonempty(meaning).or_else(|| nonempty(wiki.3)),
            wiki_title: nonempty(wiki.0),
            neutral: nonempty(neutral).map(|ipa| Reading {
                ipa,
                source: "local".into(),
            }),
        })
    }
}

fn nonempty(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

fn reading(value: &str, source: &str) -> Option<Reading> {
    if value.is_empty() {
        return None;
    }
    Some(Reading {
        ipa: value
            .split('|')
            .map(|s| format!("/{s}/"))
            .collect::<Vec<_>>()
            .join("、"),
        source: source.into(),
    })
}

fn choose_reading(ipa: &str, source: &str, wiki: &str) -> Option<Reading> {
    if source == "edit" {
        reading(ipa, "edit")
    } else {
        reading(wiki, "wiki").or_else(|| reading(ipa, source))
    }
}

/// Alias notation from imported study books does not change the user's global word key.
pub(crate) fn lookup_key(word: &str) -> String {
    let normalized = word
        .nfc()
        .collect::<String>()
        .trim()
        .replace(['’', '‘'], "'");
    if let Some(end) = normalized.strip_suffix([')', '）']) {
        if let Some(index) = end.rfind(['(', '（']) {
            let start = index + end[index..].chars().next().unwrap().len_utf8();
            let note = &end[start..];
            if let Some(rest) = note.strip_prefix(['美', '英']) {
                let rest = rest.strip_prefix('式').unwrap_or(rest);
                let spelling = rest.trim_start();
                if spelling.len() < rest.len()
                    && !spelling.is_empty()
                    && spelling
                        .chars()
                        .all(|c| c.is_ascii_alphabetic() || c == '-')
                {
                    return end[..index].trim_end().to_owned();
                }
            }
        }
    }
    normalized
}

fn build_database(path: &Path) -> Result<(), String> {
    let mut connection = Connection::open(path).map_err(error)?;
    connection
        .execute_batch(
            "PRAGMA journal_mode=DELETE;
             PRAGMA synchronous=FULL;
             PRAGMA trusted_schema=OFF;",
        )
        .map_err(error)?;
    let tx = connection.transaction().map_err(error)?;
    tx.execute_batch(
        "CREATE TABLE starter(
            key TEXT PRIMARY KEY, neutral TEXT NOT NULL, meaning TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE TABLE phonetics(
            key TEXT PRIMARY KEY, us TEXT NOT NULL, uk TEXT NOT NULL,
            us_source TEXT NOT NULL, uk_source TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE TABLE wiktionary(
            title TEXT PRIMARY KEY, us TEXT NOT NULL, uk TEXT NOT NULL, meaning TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE TABLE notices(name TEXT PRIMARY KEY, content TEXT NOT NULL) WITHOUT ROWID;",
    )
    .map_err(error)?;
    {
        let mut insert = tx
            .prepare("INSERT OR REPLACE INTO starter VALUES(?1,?2,?3)")
            .map_err(error)?;
        for line in STARTER.lines() {
            let mut fields = line.split('|');
            let key = fields.next().unwrap_or("");
            if !key.is_empty() {
                insert
                    .execute(params![
                        key,
                        fields.next().unwrap_or(""),
                        fields.next().unwrap_or("")
                    ])
                    .map_err(error)?;
            }
        }
    }
    {
        let mut phones = tx
            .prepare("INSERT OR REPLACE INTO phonetics VALUES(?1,?2,?3,?4,?5)")
            .map_err(error)?;
        read_tsv(PHONE_DATA, "key\tus\tuk\tus_source\tuk_source", 5, |row| {
            phones
                .execute(params![row[0], row[1], row[2], row[3], row[4]])
                .map_err(error)?;
            Ok(())
        })?;
    }
    {
        let mut wiki = tx
            .prepare("INSERT OR REPLACE INTO wiktionary VALUES(?1,?2,?3,?4)")
            .map_err(error)?;
        read_tsv(WIKI_DATA, "title\tus\tuk\tzh", 4, |row| {
            wiki.execute(params![row[0], row[1], row[2], row[3]])
                .map_err(error)?;
            Ok(())
        })?;
    }
    for (name, contents) in [
        ("NOTICE.txt", NOTICE),
        (
            "LICENSE-CMUdict.txt",
            include_str!("../../../lexicons/LICENSE-CMUdict.txt"),
        ),
        (
            "LICENSE-MFA.txt",
            include_str!("../../../lexicons/LICENSE-MFA.txt"),
        ),
        (
            "LICENSE-Wiktionary.txt",
            include_str!("../../../lexicons/LICENSE-Wiktionary.txt"),
        ),
    ] {
        tx.execute("INSERT INTO notices VALUES(?1,?2)", params![name, contents])
            .map_err(error)?;
    }
    tx.pragma_update(None, "application_id", APPLICATION_ID)
        .map_err(error)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)
        .map_err(error)?;
    tx.commit().map_err(error)
}

fn read_tsv(
    compressed: &[u8],
    header: &str,
    count: usize,
    mut visit: impl FnMut(&[&str]) -> Result<(), String>,
) -> Result<(), String> {
    let reader = BufReader::new(GzDecoder::new(compressed));
    let mut lines = reader.lines();
    if lines.next().transpose().map_err(error)?.as_deref() != Some(header) {
        return Err("内置词库表头不匹配。".into());
    }
    for line in lines {
        let line = line.map_err(error)?;
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != count || fields[0].is_empty() {
            return Err("内置词库行格式有误。".into());
        }
        visit(&fields)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_real_lexicon_and_keeps_accent_source_priority() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("base_lexicon.db");
        let lexicon = Lexicon::ensure(&path).unwrap();
        let water = lexicon.lookup("water（美式 water）").unwrap();
        assert_eq!(water.us.unwrap().ipa, "/ˈwɔtɚ/");
        assert_eq!(water.uk.unwrap().ipa, "/ˈwɔːtə/");
        assert!(water.meaning.unwrap().contains("水"));
        let read = lexicon.lookup("read").unwrap();
        assert_eq!(read.us.unwrap().ipa, "/riːd/、/red/");
        assert_eq!(read.uk.unwrap().ipa, "/riːd/、/red/");
        assert_eq!(
            lexicon.lookup("unlistedxyzlexledger").unwrap(),
            Lookup::default()
        );
        assert!(lexicon
            .connection
            .execute("DELETE FROM starter", [])
            .is_err());
        drop(lexicon);
        assert!(Lexicon::ensure(&path)
            .unwrap()
            .lookup("READ")
            .unwrap()
            .us
            .is_some());
    }

    #[test]
    fn ensure_does_not_replace_unrelated_db() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("existing.db");
        let db = Connection::open(&path).unwrap();
        db.execute("CREATE TABLE private(value TEXT)", []).unwrap();
        drop(db);
        assert!(Lexicon::ensure(&path).is_err());
        let db = Connection::open(&path).unwrap();
        assert!(db.prepare("SELECT value FROM private").is_ok());
    }
}
