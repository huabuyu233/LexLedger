//! SQLite persistence for user-owned data. The built-in dictionary has a separate,
//! read-only database and is deliberately not involved in these transactions.
use crate::model::{
    stable_id, Book, Entry, Log, Personal, Progress, Settings, Snapshot, Word, WriteBatch,
};
use rusqlite::{
    params, Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;

const SCHEMA_VERSION: i64 = 2;
const SCHEMA: &str = "
CREATE TABLE core_meta(
    singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
    schema_version INTEGER NOT NULL,
    revision INTEGER NOT NULL CHECK(revision >= 0)
);
INSERT INTO core_meta VALUES(1, 2, 0);

CREATE TABLE settings(
    id TEXT PRIMARY KEY,
    active_book TEXT NOT NULL, dark INTEGER NOT NULL, motion TEXT NOT NULL,
    accent TEXT NOT NULL, day_hour INTEGER NOT NULL, shortcuts TEXT NOT NULL,
    book_order TEXT NOT NULL, timezone_offset_minutes INTEGER, quick_positions TEXT NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL, version INTEGER NOT NULL, deleted_at INTEGER
);
CREATE TABLE books(
    id TEXT PRIMARY KEY, name TEXT NOT NULL,
    updated_at INTEGER NOT NULL, version INTEGER NOT NULL, deleted_at INTEGER
);
CREATE TABLE chapters(
    id TEXT PRIMARY KEY, book_id TEXT NOT NULL REFERENCES books(id),
    name TEXT NOT NULL, position INTEGER NOT NULL,
    updated_at INTEGER NOT NULL, version INTEGER NOT NULL, deleted_at INTEGER,
    UNIQUE(book_id, name)
);
CREATE TABLE global_words(
    id TEXT PRIMARY KEY, normalized_key TEXT NOT NULL UNIQUE,
    definition TEXT, note TEXT, cut INTEGER NOT NULL DEFAULT 0,
    has_personal INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL, version INTEGER NOT NULL, deleted_at INTEGER
);
CREATE TABLE book_words(
    id TEXT PRIMARY KEY, book_id TEXT NOT NULL REFERENCES books(id),
    word_id TEXT NOT NULL REFERENCES global_words(id),
    chapter_id TEXT REFERENCES chapters(id),
    position INTEGER NOT NULL, source_word TEXT NOT NULL,
    meaning TEXT, phonetic TEXT, us TEXT, uk TEXT, imported_note TEXT,
    has_anki INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL, version INTEGER NOT NULL, deleted_at INTEGER,
    UNIQUE(book_id, word_id)
);
CREATE INDEX book_words_position ON book_words(book_id, position);
CREATE TABLE imported_reviews(
    id TEXT PRIMARY KEY, membership_id TEXT NOT NULL REFERENCES book_words(id),
    position INTEGER NOT NULL, reviewed_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL, version INTEGER NOT NULL, deleted_at INTEGER,
    UNIQUE(membership_id, position)
);
CREATE TABLE progress(
    id TEXT PRIMARY KEY, membership_id TEXT NOT NULL UNIQUE REFERENCES book_words(id),
    star INTEGER NOT NULL, card_json TEXT, retry_at INTEGER,
    shuffled_card_json TEXT, shuffled_history_json TEXT NOT NULL DEFAULT '[]',
    shuffled_retry_at INTEGER, graduated_at INTEGER,
    updated_at INTEGER NOT NULL, version INTEGER NOT NULL, deleted_at INTEGER
);
CREATE TABLE reviews(
    id TEXT PRIMARY KEY, progress_id TEXT NOT NULL REFERENCES progress(id),
    position INTEGER NOT NULL, ok INTEGER NOT NULL, reviewed_at INTEGER NOT NULL,
    practice INTEGER NOT NULL,
    updated_at INTEGER NOT NULL, version INTEGER NOT NULL, deleted_at INTEGER,
    UNIQUE(progress_id, position)
);
CREATE TABLE change_log(
    id TEXT PRIMARY KEY, revision INTEGER NOT NULL, entity TEXT NOT NULL,
    entity_id TEXT NOT NULL, entity_version INTEGER NOT NULL,
    operation TEXT NOT NULL, updated_at INTEGER NOT NULL
);
CREATE INDEX change_log_revision ON change_log(revision);
";

pub struct Store {
    pub(crate) db: Connection,
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn json<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string(value).map_err(error)
}

fn parse<T: DeserializeOwned>(value: &str) -> Result<T, String> {
    serde_json::from_str(value).map_err(error)
}

fn connect(path: &Path, read_only: bool) -> Result<Connection, String> {
    let flags = if read_only {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let db = Connection::open_with_flags(path, flags).map_err(error)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(error)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")
        .map_err(error)?;
    Ok(db)
}

fn integrity(db: &Connection) -> Result<(), String> {
    let mut stmt = db.prepare("PRAGMA quick_check").map_err(error)?;
    let checks: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .map_err(error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(error)?;
    if checks.len() != 1 || checks[0] != "ok" {
        return Err(format!("数据库完整性检查失败: {}", checks.join("; ")));
    }
    let foreign_error = db
        .query_row("PRAGMA foreign_key_check", [], |_| Ok(()))
        .optional()
        .map_err(error)?;
    if foreign_error.is_some() {
        return Err("数据库存在无效的关联记录".into());
    }
    Ok(())
}

fn tables(db: &Connection) -> Result<HashSet<String>, String> {
    let mut statement = db
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")
        .map_err(error)?;
    let result = statement
        .query_map([], |r| r.get(0))
        .map_err(error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(error)?;
    Ok(result)
}

fn revision(db: &Connection) -> Result<i64, String> {
    let (version, revision): (i64, i64) = db
        .query_row(
            "SELECT schema_version, revision FROM core_meta WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(error)?;
    if version != SCHEMA_VERSION {
        return Err(format!("不支持的用户数据库版本 {version}"));
    }
    Ok(revision)
}

fn copy_database(db: &Connection, target: &Path) -> Result<(), String> {
    let target_str = target.to_str().ok_or("数据库路径不是有效的 UTF-8")?;
    // Reserve a fresh file without overwriting any existing data.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(error)?;
    let result = (|| {
        db.execute("VACUUM INTO ?1", [target_str]).map_err(error)?;
        let copied = connect(target, true)?;
        integrity(&copied)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(target);
    }
    result
}

fn backup_path(path: &Path) -> Result<PathBuf, String> {
    let filename = path
        .file_name()
        .ok_or("无效的数据库路径")?
        .to_string_lossy();
    Ok(path.with_file_name(format!("{filename}.v0.1.1-{}.backup.db", Uuid::new_v4())))
}

fn legacy_records(db: &Connection) -> Result<(i64, Vec<(String, String)>), String> {
    let rev = db
        .query_row("SELECT rev FROM meta WHERE id=1", [], |r| r.get(0))
        .map_err(error)?;
    let mut stmt = db
        .prepare("SELECT id,data FROM records ORDER BY id")
        .map_err(error)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(error)?;
    Ok((rev, rows))
}

fn legacy_batch(rows: Vec<(String, String)>) -> Result<WriteBatch, String> {
    let mut batch = WriteBatch::default();
    for (id, value) in rows {
        let result = if id == "prefs" {
            parse::<Settings>(&value).map(|prefs| batch.prefs = Some(prefs))
        } else if let Some(book_id) = id.strip_prefix("b:") {
            parse::<Book>(&value).and_then(|book| {
                if book.id != book_id {
                    return Err("词书 ID 不一致".into());
                }
                batch.books.push(book);
                Ok(())
            })
        } else if let Some(key) = id.strip_prefix("w:") {
            parse::<Personal>(&value).map(|p| batch.personal.push((key.into(), p)))
        } else if let Some(rest) = id.strip_prefix("p:") {
            let (book, key) = rest.split_once(':').ok_or("无效的学习进度 ID")?;
            parse::<Progress>(&value).map(|p| batch.progress.push((book.into(), key.into(), p)))
        } else {
            Err("未知的旧版用户记录类型".to_owned())
        };
        result.map_err(|e| format!("无法迁移旧版记录 {id}: {e}"))?;
    }
    // Imported mnemonics in an older book are only defaults. Do not overwrite
    // explicitly cleared or modified global notes.
    let mut notes: HashSet<String> = batch
        .personal
        .iter()
        .filter(|(_, p)| p.note.is_some())
        .map(|(key, _)| key.clone())
        .collect();
    for book in &mut batch.books {
        for word in &mut book.words {
            if let Some(note) = word.entry.note.take().filter(|n| !n.is_empty()) {
                if notes.insert(word.key.clone()) {
                    if let Some((_, p)) =
                        batch.personal.iter_mut().find(|(key, _)| key == &word.key)
                    {
                        p.note = Some(note.clone());
                    } else {
                        batch.personal.push((
                            word.key.clone(),
                            Personal {
                                note: Some(note),
                                ..Personal::default()
                            },
                        ));
                    }
                }
            }
        }
    }
    Ok(batch)
}

impl Store {
    /// Open a database at a caller-selected path. An existing unrecognized
    /// database is rejected; only a previously nonexistent file is initialized.
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_impl(path, true)
    }

    /// Selecting an existing user database must never initialize a new file,
    /// even if the selected directory has vanished in the meantime.
    pub fn open_existing(path: &Path) -> Result<Self, String> {
        Self::open_impl(path, false)
    }

    fn open_impl(path: &Path, create_missing: bool) -> Result<Self, String> {
        if path == Path::new(":memory:") {
            if !create_missing {
                return Err("不能将内存数据库用作已有学习数据".into());
            }
            let db = Connection::open_in_memory().map_err(error)?;
            db.execute_batch("PRAGMA foreign_keys=ON;").map_err(error)?;
            db.execute_batch(SCHEMA).map_err(error)?;
            return Ok(Self { db });
        }
        let created = if create_missing {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(_) => true,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false,
                Err(e) => return Err(error(e)),
            }
        } else {
            false
        };
        let mut db = connect(path, false)?;
        integrity(&db)?;
        let present = tables(&db)?;
        if created {
            let tx = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(error)?;
            tx.execute_batch(SCHEMA).map_err(error)?;
            tx.commit().map_err(error)?;
        } else if present.contains("core_meta") {
            revision(&db)?;
        } else if present.len() == 2 && present.contains("records") && present.contains("meta") {
            migrate(&mut db, path)?;
        } else {
            return Err("所选文件不是受支持的单词簿用户数据库".into());
        }
        // Additive upgrade for databases created by the first v2 builds.
        if db
            .prepare("SELECT quick_positions FROM settings LIMIT 0")
            .is_err()
        {
            db.execute_batch(
                "ALTER TABLE settings ADD COLUMN quick_positions TEXT NOT NULL DEFAULT '{}'",
            )
            .map_err(error)?;
        }
        // Additive upgrade for databases created before the independent
        // shuffled track existed. Existing ordered progress is left untouched.
        if db
            .prepare("SELECT shuffled_card_json FROM progress LIMIT 0")
            .is_err()
        {
            db.execute_batch(
                "ALTER TABLE progress ADD COLUMN shuffled_card_json TEXT;
                 ALTER TABLE progress ADD COLUMN shuffled_history_json TEXT NOT NULL DEFAULT '[]';
                 ALTER TABLE progress ADD COLUMN shuffled_retry_at INTEGER;
                 ALTER TABLE progress ADD COLUMN graduated_at INTEGER;",
            )
            .map_err(error)?;
        }
        // WAL is used only for the writable user database.
        db.execute_batch("PRAGMA journal_mode=WAL;")
            .map_err(error)?;
        let store = Self { db };
        // Validate all required relations and JSON payloads before treating the
        // database as usable.
        store.load()?;
        Ok(store)
    }

    pub fn load(&self) -> Result<Snapshot, String> {
        let tx = self.db.unchecked_transaction().map_err(error)?;
        let result = read_snapshot(&tx)?;
        tx.commit().map_err(error)?;
        Ok(result)
    }

    pub(crate) fn current_revision(&self) -> Result<i64, String> {
        revision(&self.db)
    }

    pub fn save(
        &mut self,
        expected_revision: i64,
        batch: &WriteBatch,
        at_ms: i64,
    ) -> Result<i64, String> {
        self.save_with_sync(expected_revision, batch, at_ms, None)
    }

    pub(crate) fn save_with_sync(
        &mut self,
        expected_revision: i64,
        batch: &WriteBatch,
        at_ms: i64,
        checkpoint: Option<(&str, &str)>,
    ) -> Result<i64, String> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        let current = revision(&tx)?;
        if current != expected_revision {
            return Err("数据已在其他窗口更新，请重新打开单词簿。".into());
        }
        if let Some((target, state)) = checkpoint {
            tx.execute(
                "INSERT INTO sync_state(target,state) VALUES(?1,?2)
                ON CONFLICT(target) DO UPDATE SET state=excluded.state",
                params![target, state],
            )
            .map_err(error)?;
        }
        if checkpoint.is_none()
            && batch.prefs.is_none()
            && batch.books.is_empty()
            && batch.delete_books.is_empty()
            && batch.reset_progress.is_empty()
            && batch.personal.is_empty()
            && batch.progress.is_empty()
        {
            tx.commit().map_err(error)?;
            return Ok(current);
        }
        let next = current.checked_add(1).ok_or("数据库版本号已达到上限")?;
        if tx
            .execute(
                "UPDATE core_meta SET revision=?1 WHERE singleton=1 AND revision=?2",
                params![next, expected_revision],
            )
            .map_err(error)?
            != 1
        {
            return Err("数据已在其他窗口更新，请重新打开单词簿。".into());
        }
        write_batch(&tx, batch, next, at_ms)?;
        tx.commit().map_err(error)?;
        Ok(next)
    }

    pub fn copy_to(&self, target: &Path) -> Result<(), String> {
        copy_database(&self.db, target)?;
        let verified = connect(target, true).and_then(|db| revision(&db));
        if let Err(error) = verified {
            let _ = std::fs::remove_file(target);
            return Err(error);
        }
        Ok(())
    }
}

fn migrate(db: &mut Connection, path: &Path) -> Result<(), String> {
    // A verified, independently readable backup exists before any schema
    // changes. Compare the complete record set while holding the write lock
    // so another instance cannot alter the data between backup and migration.
    let backup = backup_path(path)?;
    copy_database(db, &backup)?;
    let original = {
        let verify = connect(&backup, true)?;
        legacy_records(&verify)?
    };
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(error)?;
    // Another instance may have completed the migration while VACUUM was
    // running. The schema marker takes precedence over a legacy record set
    // that we intentionally retain.
    if tables(&tx)?.contains("core_meta") {
        revision(&tx)?;
        tx.commit().map_err(error)?;
        let _ = std::fs::remove_file(&backup);
        return Ok(());
    }
    if legacy_records(&tx)? != original {
        return Err("备份期间数据库发生变化，请关闭旧版程序后重试迁移".into());
    }
    let (old_revision, rows) = original;
    let batch = legacy_batch(rows)?;
    let at = chrono::Utc::now().timestamp_millis();
    tx.execute_batch(SCHEMA).map_err(error)?;
    write_batch(&tx, &batch, old_revision, at)?;
    tx.execute(
        "UPDATE core_meta SET revision=?1 WHERE singleton=1",
        [old_revision],
    )
    .map_err(error)?;
    verify_migration(&tx, &batch)?;
    // Keep the legacy records untouched for auditing. Refuse writes from a
    // v0.1.1 instance so that it cannot silently fork the user's history.
    for table in ["records", "meta"] {
        for event in ["INSERT", "UPDATE", "DELETE"] {
            tx.execute_batch(&format!(
                "CREATE TRIGGER block_legacy_{table}_{event} BEFORE {event} ON {table}
                 BEGIN SELECT RAISE(ABORT, '数据库已升级，请使用新版单词簿'); END;"
            ))
            .map_err(error)?;
        }
    }
    integrity(&tx)?;
    tx.commit().map_err(error)?;
    Ok(())
}

fn read_snapshot(db: &Connection) -> Result<Snapshot, String> {
    let mut result = Snapshot {
        revision: revision(db)?,
        prefs: read_settings(db)?,
        ..Snapshot::default()
    };
    read_books(db, &mut result)?;
    read_personal(db, &mut result)?;
    read_progress(db, &mut result)?;
    Ok(result)
}

/// Verify the old user-facing data before the migration transaction can commit.
/// New database-only IDs may have been created for rows that lacked one.
fn verify_migration(db: &Connection, expected: &WriteBatch) -> Result<(), String> {
    let actual = read_snapshot(db)?;
    if expected.books.len() != actual.books.len()
        || expected.personal.len() != actual.personal.len()
        || expected.progress.len() != actual.progress.len()
    {
        return Err("迁移后记录数量不一致".into());
    }
    for book in &expected.books {
        let new = actual
            .books
            .iter()
            .find(|b| b.id == book.id)
            .ok_or("迁移后缺少词书")?;
        if book.name != new.name
            || book.words.len() != new.words.len()
            || book.words.iter().zip(&new.words).any(|(old, new)| {
                old.key != new.key
                    || old.entry != new.entry
                    || (!old.id.is_empty() && old.id != new.id)
            })
        {
            return Err(format!("迁移后词书内容不一致: {}", book.id));
        }
    }
    for (key, personal) in &expected.personal {
        if actual.personal.get(key) != Some(personal) {
            return Err(format!("迁移后全局词条记录不一致: {key}"));
        }
    }
    for (book, key, progress) in &expected.progress {
        let new = actual
            .progress
            .get(&(book.clone(), key.clone()))
            .ok_or("迁移后缺少词书学习记录")?;
        if progress.star != new.star
            || progress.card != new.card
            || progress.retry != new.retry
            || progress.shuffled_card != new.shuffled_card
            || progress.shuffled_retry != new.shuffled_retry
            || progress.graduated_at != new.graduated_at
            || progress.shuffled_history.len() != new.shuffled_history.len()
            || progress
                .shuffled_history
                .iter()
                .zip(&new.shuffled_history)
                .any(|(old, new)| {
                    old.ok != new.ok
                        || old.at != new.at
                        || old.practice != new.practice
                        || (!old.id.is_empty() && old.id != new.id)
                })
            || progress.history.len() != new.history.len()
            || progress.history.iter().zip(&new.history).any(|(old, new)| {
                old.ok != new.ok
                    || old.at != new.at
                    || old.practice != new.practice
                    || (!old.id.is_empty() && old.id != new.id)
            })
        {
            return Err(format!("迁移后学习进度不一致: {book}/{key}"));
        }
    }
    if let Some(prefs) = &expected.prefs {
        let mut expected = prefs.clone();
        // Match the old frontend's active book fallback if it was unset.
        if !actual.books.iter().any(|book| book.id == expected.active) {
            expected.active = actual
                .books
                .first()
                .map(|b| b.id.clone())
                .unwrap_or_default();
        }
        if expected != actual.prefs {
            return Err("迁移后设置内容不一致".into());
        }
    }
    Ok(())
}

fn change(tx: &Transaction<'_>, rev: i64, entity: &str, id: &str, at: i64) -> Result<(), String> {
    // All entity names in this function are internal constants.
    let version: i64 = tx
        .query_row(
            &format!("SELECT version FROM {entity} WHERE id=?1"),
            [id],
            |r| r.get(0),
        )
        .map_err(error)?;
    tx.execute(
        "INSERT INTO change_log(id,revision,entity,entity_id,entity_version,operation,updated_at)
         VALUES(?1,?2,?3,?4,?5,'upsert',?6)",
        params![Uuid::new_v4().to_string(), rev, entity, id, version, at],
    )
    .map_err(error)?;
    Ok(())
}

fn ensure_word(tx: &Transaction<'_>, key: &str, rev: i64, at: i64) -> Result<String, String> {
    if key.trim().is_empty() {
        return Err("无效的单词键".into());
    }
    let id = stable_id("global-word", key);
    if tx
        .execute(
            "INSERT INTO global_words(id,normalized_key,updated_at,version)
         VALUES(?1,?2,?3,1) ON CONFLICT(normalized_key) DO NOTHING",
            params![id, key, at],
        )
        .map_err(error)?
        == 1
    {
        change(tx, rev, "global_words", &id, at)?;
    }
    tx.query_row(
        "SELECT id FROM global_words WHERE normalized_key=?1 AND deleted_at IS NULL",
        [key],
        |r| r.get(0),
    )
    .map_err(error)
}

fn write_batch(tx: &Transaction<'_>, batch: &WriteBatch, rev: i64, at: i64) -> Result<(), String> {
    for id in &batch.delete_books {
        let changed = tx
            .execute(
                "UPDATE books SET deleted_at=?1,updated_at=?1,version=version+1
                 WHERE id=?2 AND deleted_at IS NULL",
                params![at, id],
            )
            .map_err(error)?;
        if changed != 0 {
            change(tx, rev, "books", id, at)?;
        }
    }
    for id in &batch.reset_progress {
        tx.execute(
            "DELETE FROM reviews WHERE progress_id IN (
                SELECT p.id FROM progress p JOIN book_words bw ON bw.id=p.membership_id
                WHERE bw.book_id=?1
            )",
            [id],
        )
        .map_err(error)?;
        tx.execute(
            "DELETE FROM progress WHERE membership_id IN (
                SELECT id FROM book_words WHERE book_id=?1
            )",
            [id],
        )
        .map_err(error)?;
    }
    for book in &batch.books {
        insert_book(tx, book, rev, at)?;
    }
    for (key, personal) in &batch.personal {
        let id = ensure_word(tx, key, rev, at)?;
        let changed = tx
            .execute(
                "UPDATE global_words SET definition=?1,note=?2,cut=?3,has_personal=1,
                updated_at=?4,version=version+1
             WHERE id=?5 AND (definition IS NOT ?1 OR note IS NOT ?2 OR cut<>?3 OR has_personal=0)",
                params![personal.definition, personal.note, personal.cut, at, id],
            )
            .map_err(error)?;
        if changed != 0 {
            change(tx, rev, "global_words", &id, at)?;
        }
    }
    for (book, key, progress) in &batch.progress {
        let reset = !batch.reset_reviews.is_empty()
            && batch.reset_reviews.contains(&(book.clone(), key.clone()));
        put_progress(tx, book, key, progress, reset, rev, at)?;
    }
    if let Some(prefs) = &batch.prefs {
        let id = stable_id("settings", "local");
        tx.execute(
            "INSERT INTO settings(id,active_book,dark,motion,accent,day_hour,shortcuts,book_order,
                timezone_offset_minutes,updated_at,version,quick_positions)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,1,?11)
             ON CONFLICT(id) DO UPDATE SET active_book=excluded.active_book,dark=excluded.dark,
                 motion=excluded.motion,accent=excluded.accent,day_hour=excluded.day_hour,
                 shortcuts=excluded.shortcuts,book_order=excluded.book_order,
                 timezone_offset_minutes=excluded.timezone_offset_minutes,
                 quick_positions=excluded.quick_positions,
                 updated_at=excluded.updated_at,version=settings.version+1,deleted_at=NULL",
            params![
                id,
                prefs.active,
                prefs.dark,
                prefs.motion,
                prefs.accent,
                prefs.hour,
                json(&prefs.shortcuts)?,
                json(&prefs.order)?,
                prefs.timezone_offset_minutes,
                at,
                json(&prefs.quick_positions)?
            ],
        )
        .map_err(error)?;
        change(tx, rev, "settings", &id, at)?;
    }
    Ok(())
}

fn insert_book(tx: &Transaction<'_>, book: &Book, rev: i64, at: i64) -> Result<(), String> {
    Uuid::parse_str(&book.id).map_err(|_| format!("无效的词书 UUID: {}", book.id))?;
    tx.execute(
        "INSERT INTO books(id,name,updated_at,version) VALUES(?1,?2,?3,1)",
        params![book.id, book.name, at],
    )
    .map_err(error)?;
    change(tx, rev, "books", &book.id, at)?;
    let mut chapters = HashMap::<String, String>::new();
    for (position, word) in book.words.iter().enumerate() {
        let word_id = ensure_word(tx, &word.key, rev, at)?;
        let chapter = if let Some(name) = &word.entry.unit {
            if let Some(id) = chapters.get(name) {
                Some(id.clone())
            } else {
                let id = stable_id("chapter", &format!("{}/{}", book.id, name));
                tx.execute(
                    "INSERT INTO chapters(id,book_id,name,position,updated_at,version)
                     VALUES(?1,?2,?3,?4,?5,1)",
                    params![id, book.id, name, chapters.len() as i64, at],
                )
                .map_err(error)?;
                change(tx, rev, "chapters", &id, at)?;
                chapters.insert(name.clone(), id.clone());
                Some(id)
            }
        } else {
            None
        };
        let id = if word.id.is_empty() {
            stable_id("membership", &format!("{}/{}", book.id, word.key))
        } else {
            Uuid::parse_str(&word.id).map_err(|_| format!("无效的词书词条 UUID: {}", word.id))?;
            word.id.clone()
        };
        tx.execute(
            "INSERT INTO book_words(id,book_id,word_id,chapter_id,position,source_word,
                 meaning,phonetic,us,uk,imported_note,has_anki,updated_at,version)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,1)",
            params![
                id,
                book.id,
                word_id,
                chapter,
                position as i64,
                word.entry.word,
                word.entry.meaning,
                word.entry.phonetic,
                word.entry.us,
                word.entry.uk,
                word.entry.note,
                word.entry.anki.is_some(),
                at
            ],
        )
        .map_err(error)?;
        change(tx, rev, "book_words", &id, at)?;
        if let Some(history) = &word.entry.anki {
            for (position, timestamp) in history.iter().enumerate() {
                let review_id = stable_id("imported-review", &format!("{id}/{position}"));
                tx.execute(
                    "INSERT INTO imported_reviews(id,membership_id,position,reviewed_at,updated_at,version)
                     VALUES(?1,?2,?3,?4,?5,1)",
                    params![review_id,id,position as i64,timestamp,at],
                ).map_err(error)?;
                change(tx, rev, "imported_reviews", &review_id, at)?;
            }
        }
    }
    Ok(())
}

fn put_progress(
    tx: &Transaction<'_>,
    book: &str,
    key: &str,
    p: &Progress,
    reset_reviews: bool,
    rev: i64,
    at: i64,
) -> Result<(), String> {
    let membership: String = tx
        .query_row(
            "SELECT bw.id FROM book_words bw JOIN global_words w ON w.id=bw.word_id
         WHERE bw.book_id=?1 AND w.normalized_key=?2 AND bw.deleted_at IS NULL",
            params![book, key],
            |r| r.get(0),
        )
        .optional()
        .map_err(error)?
        .ok_or_else(|| format!("找不到学习进度关联的词条 {book}/{key}"))?;
    let progress_id = stable_id("progress", &membership);
    if reset_reviews {
        tx.execute("DELETE FROM reviews WHERE progress_id=?1", [&progress_id])
            .map_err(error)?;
    }
    let card = p.card.as_ref().map(json).transpose()?;
    let shuffled_card = p.shuffled_card.as_ref().map(json).transpose()?;
    let shuffled_history = json(&p.shuffled_history)?;
    tx.execute(
        "INSERT INTO progress(id,membership_id,star,card_json,retry_at,shuffled_card_json,
           shuffled_history_json,shuffled_retry_at,graduated_at,updated_at,version)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,1)
         ON CONFLICT(membership_id) DO UPDATE SET star=excluded.star,card_json=excluded.card_json,
           retry_at=excluded.retry_at,shuffled_card_json=excluded.shuffled_card_json,
           shuffled_history_json=excluded.shuffled_history_json,
           shuffled_retry_at=excluded.shuffled_retry_at,graduated_at=excluded.graduated_at,
           updated_at=excluded.updated_at,version=progress.version+1,
           deleted_at=NULL",
        params![
            progress_id,
            membership,
            p.star,
            card,
            p.retry,
            shuffled_card,
            shuffled_history,
            p.shuffled_retry,
            p.graduated_at,
            at
        ],
    )
    .map_err(error)?;
    change(tx, rev, "progress", &progress_id, at)?;
    // Only changed/new review rows are written. Stable positions and IDs keep
    // an in-session correction attached to its original historical event.
    let mut current = HashMap::<i64, (String, bool, i64, bool)>::new();
    {
        let mut stmt = tx
            .prepare(
                "SELECT position,id,ok,reviewed_at,practice FROM reviews
             WHERE progress_id=?1 AND deleted_at IS NULL",
            )
            .map_err(error)?;
        let rows = stmt
            .query_map([&progress_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?),
                ))
            })
            .map_err(error)?;
        for row in rows {
            let (position, existing) = row.map_err(error)?;
            current.insert(position, existing);
        }
    }
    for (position, log) in p.history.iter().enumerate() {
        let position = position as i64;
        if let Some((id, old_ok, old_at, old_practice)) = current.remove(&position) {
            if (!log.id.is_empty() && log.id != id)
                || old_at != log.at
                || old_practice != log.practice
            {
                return Err("历史打卡记录不能替换为其他记录".into());
            }
            if old_ok != log.ok {
                tx.execute(
                    "UPDATE reviews SET ok=?1,updated_at=?2,version=version+1 WHERE id=?3",
                    params![log.ok, at, id],
                )
                .map_err(error)?;
                change(tx, rev, "reviews", &id, at)?;
            }
        } else {
            let id = if log.id.is_empty() {
                stable_id("review", &format!("{progress_id}/{position}"))
            } else {
                Uuid::parse_str(&log.id).map_err(|_| format!("无效的打卡 UUID: {}", log.id))?;
                log.id.clone()
            };
            tx.execute(
                "INSERT INTO reviews(id,progress_id,position,ok,reviewed_at,practice,updated_at,version)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,1)",
                params![id,progress_id,position,log.ok,log.at,log.practice,at],
            ).map_err(error)?;
            change(tx, rev, "reviews", &id, at)?;
        }
    }
    if !current.is_empty() {
        return Err("本操作不能删除打卡历史".into());
    }
    Ok(())
}

fn read_settings(db: &Connection) -> Result<Settings, String> {
    let raw = db.query_row(
        "SELECT active_book,dark,motion,accent,day_hour,shortcuts,book_order,timezone_offset_minutes,quick_positions
         FROM settings WHERE deleted_at IS NULL",
        [],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,
            r.get::<_,String>(5)?,r.get::<_,String>(6)?,r.get(7)?,r.get::<_,String>(8)?)),
    ).optional().map_err(error)?;
    if let Some((
        active,
        dark,
        motion,
        accent,
        hour,
        shortcuts,
        order,
        timezone_offset_minutes,
        quick_positions,
    )) = raw
    {
        Ok(Settings {
            active,
            dark,
            motion,
            accent,
            hour,
            shortcuts: parse(&shortcuts)?,
            order: parse(&order)?,
            quick_positions: parse(&quick_positions)?,
            timezone_offset_minutes,
        })
    } else {
        Ok(Settings::default())
    }
}

fn read_books(db: &Connection, result: &mut Snapshot) -> Result<(), String> {
    let mut books = HashMap::<String, Book>::new();
    {
        let mut stmt = db
            .prepare("SELECT id,name FROM books WHERE deleted_at IS NULL")
            .map_err(error)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Book {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    words: Vec::new(),
                })
            })
            .map_err(error)?;
        for row in rows {
            let book = row.map_err(error)?;
            books.insert(book.id.clone(), book);
        }
    }
    let mut anki = HashMap::<String, Vec<i64>>::new();
    {
        let mut stmt = db
            .prepare(
                "SELECT membership_id,reviewed_at FROM imported_reviews WHERE deleted_at IS NULL
             ORDER BY membership_id,position",
            )
            .map_err(error)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(error)?;
        for row in rows {
            let (membership, at) = row.map_err(error)?;
            anki.entry(membership).or_default().push(at);
        }
    }
    {
        let mut stmt = db
            .prepare(
                "SELECT bw.book_id,bw.id,w.normalized_key,bw.source_word,bw.meaning,
                 bw.phonetic,bw.us,bw.uk,bw.imported_note,c.name,bw.has_anki
             FROM book_words bw JOIN global_words w ON w.id=bw.word_id
             JOIN books b ON b.id=bw.book_id LEFT JOIN chapters c ON c.id=bw.chapter_id
             WHERE bw.deleted_at IS NULL AND b.deleted_at IS NULL AND w.deleted_at IS NULL
             ORDER BY bw.book_id,bw.position",
            )
            .map_err(error)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Word {
                        id: r.get(1)?,
                        key: r.get(2)?,
                        entry: Entry {
                            word: r.get(3)?,
                            meaning: r.get(4)?,
                            phonetic: r.get(5)?,
                            us: r.get(6)?,
                            uk: r.get(7)?,
                            note: r.get(8)?,
                            unit: r.get(9)?,
                            anki: None,
                        },
                    },
                    r.get::<_, bool>(10)?,
                ))
            })
            .map_err(error)?;
        for row in rows {
            let (book_id, mut word, has_anki) = row.map_err(error)?;
            if has_anki {
                word.entry.anki = Some(anki.remove(&word.id).unwrap_or_default());
            }
            books
                .get_mut(&book_id)
                .ok_or("词书关联记录无效")?
                .words
                .push(word);
        }
    }
    let mut unordered: Vec<_> = books.into_values().collect();
    unordered.sort_by(|a, b| {
        let pos = |id: &str| {
            result
                .prefs
                .order
                .iter()
                .position(|x| x == id)
                .map(|v| v as i64)
                .unwrap_or(-1)
        };
        pos(&a.id).cmp(&pos(&b.id)).then_with(|| a.id.cmp(&b.id))
    });
    result.books = unordered;
    if !result.books.iter().any(|b| b.id == result.prefs.active) {
        result.prefs.active = result
            .books
            .first()
            .map(|b| b.id.clone())
            .unwrap_or_default();
    }
    Ok(())
}

fn read_personal(db: &Connection, result: &mut Snapshot) -> Result<(), String> {
    let mut stmt = db
        .prepare(
            "SELECT normalized_key,definition,note,cut FROM global_words
         WHERE deleted_at IS NULL AND has_personal=1",
        )
        .map_err(error)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                Personal {
                    definition: r.get(1)?,
                    note: r.get(2)?,
                    cut: r.get(3)?,
                },
            ))
        })
        .map_err(error)?;
    for row in rows {
        let (key, personal) = row.map_err(error)?;
        result.personal.insert(key, personal);
    }
    Ok(())
}

fn read_progress(db: &Connection, result: &mut Snapshot) -> Result<(), String> {
    let mut history = HashMap::<String, Vec<Log>>::new();
    {
        let mut stmt = db
            .prepare(
                "SELECT progress_id,id,ok,reviewed_at,practice FROM reviews
             WHERE deleted_at IS NULL ORDER BY progress_id,position",
            )
            .map_err(error)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Log {
                        id: r.get(1)?,
                        ok: r.get(2)?,
                        at: r.get(3)?,
                        practice: r.get(4)?,
                    },
                ))
            })
            .map_err(error)?;
        for row in rows {
            let (id, log) = row.map_err(error)?;
            history.entry(id).or_default().push(log);
        }
    }
    let mut stmt = db
        .prepare(
            "SELECT bw.book_id,w.normalized_key,p.id,p.star,p.card_json,p.retry_at,
                    p.shuffled_card_json,p.shuffled_history_json,p.shuffled_retry_at,p.graduated_at
         FROM progress p JOIN book_words bw ON bw.id=p.membership_id
         JOIN global_words w ON w.id=bw.word_id JOIN books b ON b.id=bw.book_id
         WHERE p.deleted_at IS NULL AND bw.deleted_at IS NULL
           AND w.deleted_at IS NULL AND b.deleted_at IS NULL",
        )
        .map_err(error)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, bool>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, Option<i64>>(8)?,
                r.get::<_, Option<i64>>(9)?,
            ))
        })
        .map_err(error)?;
    for row in rows {
        let (book, key, id, star, card, retry, shuffled_card, shuffled_history, shuffled_retry, graduated_at) =
            row.map_err(error)?;
        result.progress.insert(
            (book, key),
            Progress {
                star,
                card: card.as_deref().map(parse).transpose()?,
                retry,
                history: history.remove(&id).unwrap_or_default(),
                shuffled_card: shuffled_card.as_deref().map(parse).transpose()?,
                shuffled_history: parse(&shuffled_history)?,
                shuffled_retry,
                graduated_at,
            },
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_book(id: &str, name: &str) -> Book {
        Book {
            id: id.into(),
            name: name.into(),
            words: vec![Word {
                id: String::new(),
                key: "bank".into(),
                entry: Entry {
                    word: "bank".into(),
                    unit: Some("Unit 1".into()),
                    meaning: Some("银行".into()),
                    anki: Some(vec![11, 22]),
                    ..Entry::default()
                },
            }],
        }
    }

    #[test]
    fn note_is_global_progress_is_per_book_and_revision_is_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user_data.db");
        let first = Uuid::new_v4().to_string();
        let second = Uuid::new_v4().to_string();
        let mut store = Store::open(&path).unwrap();
        let mut prefs = Settings::default();
        prefs.order = vec![second.clone(), first.clone()];
        prefs.active = first.clone();
        let batch = WriteBatch {
            prefs: Some(prefs),
            books: vec![sample_book(&first, "A"), sample_book(&second, "B")],
            personal: vec![(
                "bank".into(),
                Personal {
                    note: Some("河岸".into()),
                    ..Personal::default()
                },
            )],
            progress: vec![(
                first.clone(),
                "bank".into(),
                Progress {
                    star: true,
                    card: Some(json!({"due":"2026-12-23T00:00:00.000Z","stability":1})),
                    history: vec![Log {
                        id: String::new(),
                        ok: false,
                        at: 12,
                        practice: false,
                    }],
                    retry: Some(12),
                    ..Default::default()
                },
            )],
            ..Default::default()
        };
        assert_eq!(store.save(0, &batch, 20).unwrap(), 1);
        assert!(store
            .save(
                0,
                &WriteBatch {
                    personal: vec![("bank".into(), Personal::default())],
                    ..WriteBatch::default()
                },
                30
            )
            .is_err());
        let original = store.load().unwrap();
        assert_eq!(original.books[0].id, second);
        assert_ne!(original.books[0].words[0].id, original.books[1].words[0].id);
        assert_eq!(original.books[0].words[0].entry.anki, Some(vec![11, 22]));
        assert_eq!(original.personal["bank"].note.as_deref(), Some("河岸"));
        let key: (String, String) = (first.clone(), "bank".into());
        let mut progress = original.progress[&key].clone();
        let review = progress.history[0].id.clone();
        progress.history[0].ok = true;
        assert_eq!(
            store
                .save(
                    1,
                    &WriteBatch {
                        progress: vec![(first.clone(), "bank".into(), progress)],
                        ..WriteBatch::default()
                    },
                    31
                )
                .unwrap(),
            2
        );
        let snap = store.load().unwrap();
        assert_eq!(snap.progress.len(), 1);
        assert_eq!(snap.progress[&key].history[0].id, review);
        assert!(snap.progress[&key].history[0].ok);
        assert_eq!(snap.personal["bank"].note.as_deref(), Some("河岸"));
        let count: i64 = store
            .db
            .query_row("SELECT count(*) FROM global_words", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let copy = dir.path().join("copy.db");
        store.copy_to(&copy).unwrap();
        assert!(store.copy_to(&copy).is_err());
        let reopened = Store::open(&copy).unwrap().load().unwrap();
        assert_eq!(reopened.revision, 2);
        assert_eq!(reopened.progress, snap.progress);
    }

    #[test]
    fn migrates_legacy_database_once_preserving_data_and_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user_data.db");
        let id = Uuid::new_v4().to_string();
        let legacy = Connection::open(&path).unwrap();
        legacy
            .execute_batch(
                "CREATE TABLE records(id TEXT PRIMARY KEY,data TEXT NOT NULL);
            CREATE TABLE meta(id INTEGER PRIMARY KEY,rev INTEGER NOT NULL);
            INSERT INTO meta VALUES(1,7);",
            )
            .unwrap();
        let values = vec![
            (
                "prefs".to_owned(),
                json!({"active":id,"order":[id],"accent":"uk","hour":6,"dark":true}),
            ),
            (
                format!("b:{id}"),
                json!({"id":id,"name":"旧词书","words":[{"word":"bank",
                "key":"bank","unit":"Unit 1","meaning":"银行","anki":[12,23]}]}),
            ),
            (
                "w:bank".into(),
                json!({"note":"旧助记","cut":true,"definition":"岸"}),
            ),
            (
                format!("p:{id}:bank"),
                json!({"star":true,"retry":123,
                "card":{"stability":1.23,"due":"2027-01-01T00:00:00.000Z"},
                "history":[{"ok":false,"at":123,"practice":false},{"ok":true,"at":456,"practice":true}]}),
            ),
        ];
        for (key, value) in values {
            legacy
                .execute(
                    "INSERT INTO records VALUES(?1,?2)",
                    params![key, value.to_string()],
                )
                .unwrap();
        }
        drop(legacy);
        let store = Store::open(&path).unwrap();
        let snap = store.load().unwrap();
        assert_eq!(snap.revision, 7);
        assert_eq!(snap.prefs.accent, "uk");
        assert_eq!(snap.prefs.hour, 6);
        assert_eq!(snap.personal["bank"].note.as_deref(), Some("旧助记"));
        assert!(snap.personal["bank"].cut);
        assert_eq!(snap.books[0].words[0].entry.anki, Some(vec![12, 23]));
        let progress = &snap.progress[&(id.clone(), "bank".into())];
        assert_eq!(progress.history[0].at, 123);
        assert_eq!(progress.history[1].at, 456);
        assert!(progress.history[1].practice);
        assert_eq!(progress.card.as_ref().unwrap()["stability"], json!(1.23));
        assert!(store
            .db
            .execute("UPDATE meta SET rev=8 WHERE id=1", [])
            .is_err());
        drop(store);
        let reopened = Store::open(&path).unwrap().load().unwrap();
        assert_eq!(reopened.progress, snap.progress);
        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().ends_with(".backup.db"))
            .collect();
        assert_eq!(backups.len(), 1);
        let backup = connect(&backups[0], true).unwrap();
        assert_eq!(legacy_records(&backup).unwrap().0, 7);
        assert!(!tables(&backup).unwrap().contains("core_meta"));
    }

    #[test]
    fn rejects_unrelated_existing_database_and_rolls_back_failed_migration() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.db");
        assert!(Store::open_existing(&missing).is_err());
        assert!(!missing.exists());
        let other = dir.path().join("other.db");
        let db = Connection::open(&other).unwrap();
        db.execute("CREATE TABLE unrelated(id INTEGER)", [])
            .unwrap();
        drop(db);
        assert!(Store::open(&other).is_err());
        let path = dir.path().join("legacy.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE records(id TEXT PRIMARY KEY,data TEXT NOT NULL);
            CREATE TABLE meta(id INTEGER PRIMARY KEY,rev INTEGER NOT NULL);
            INSERT INTO meta VALUES(1,3);
            INSERT INTO records VALUES('prefs','invalid JSON');",
        )
        .unwrap();
        drop(db);
        assert!(Store::open(&path).is_err());
        let db = connect(&path, true).unwrap();
        assert!(!tables(&db).unwrap().contains("core_meta"));
        assert_eq!(legacy_records(&db).unwrap().0, 3);
    }
}
