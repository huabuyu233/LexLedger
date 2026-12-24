//! A profile owns an append-only chain of small commit markers. Only changed
//! records go into a gzip pack. A marker is published last and never replaced.
use super::remote::{Remote, Target, MAX_PACK};
use super::*;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    io::{Read, Write},
    time::Duration,
};

type Records = BTreeMap<String, Value>;
const MAX_RAW: usize = 64 * 1024 * 1024;
#[derive(Serialize, Deserialize, Default)]
struct Cursor {
    sequence: u64,
    head: String,
    hashes: BTreeMap<String, String>,
}
#[derive(Serialize, Deserialize)]
struct Commit {
    version: u8,
    profile: Uuid,
    sequence: u64,
    parent: String,
    blob: Uuid,
    checksum: String,
}
fn invalid() -> ApiError {
    error("sync_invalid", "远端数据缺失、损坏或版本不兼容，本次未合并")
}
fn size() -> ApiError {
    error("sync_size", "本次同步包过大")
}
fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn hash(v: &Value) -> String {
    digest(v.to_string().as_bytes())
}
fn decode<T: serde::de::DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|_| invalid())
}
fn pack(records: &Records) -> Result<Vec<u8>> {
    let raw = serde_json::to_vec(records).map_err(|_| invalid())?;
    if raw.len() > MAX_RAW {
        return Err(size());
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&raw).map_err(|_| invalid())?;
    let bytes = encoder.finish().map_err(|_| invalid())?;
    if bytes.len() > MAX_PACK {
        return Err(size());
    }
    Ok(bytes)
}
fn unpack(bytes: &[u8], budget: &mut usize) -> Result<Records> {
    let mut raw = Vec::new();
    GzDecoder::new(bytes)
        .take((*budget + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|_| invalid())?;
    *budget = budget.checked_sub(raw.len()).ok_or_else(size)?;
    serde_json::from_slice(&raw).map_err(|_| invalid())
}

fn records(s: &Snapshot, base: &Cursor) -> Records {
    let mut result = Records::new();
    for b in &s.books {
        // Import always creates a new UUID. Already-published books are immutable.
        let id = format!("book:{}", b.id);
        if base.hashes.contains_key(&id) {
            continue;
        }
        result.insert(id, crate::book_format::document(b));
        let history: BTreeMap<_, _> = b
            .words
            .iter()
            .filter_map(|w| w.entry.anki.as_ref().map(|a| (&w.id, a)))
            .collect();
        if !history.is_empty() {
            result.insert(format!("anki:{}", b.id), json!(history));
        }
    }
    for (key, p) in &s.personal {
        if let Some(n) = &p.note {
            result.insert(format!("note:{key}"), json!(n));
        }
        if let Some(d) = &p.definition {
            result.insert(format!("definition:{key}"), json!(d));
        }
        if p.cut {
            result.insert(format!("cut:{key}"), json!(true));
        }
    }
    for ((book, key), p) in &s.progress {
        if p.star {
            result.insert(format!("star:{book}:{key}"), json!(true));
        }
        if !p.history.is_empty()
            || p.retry.is_some()
            || p.card.is_some()
            || !p.shuffled_history.is_empty()
            || p.shuffled_retry.is_some()
            || p.shuffled_card.is_some()
            || p.graduated_at.is_some()
        {
            result.insert(
                format!("study:{book}:{key}"),
                json!({
                    "history": p.history,
                    "card": p.card,
                    "retry": p.retry,
                    "shuffledHistory": p.shuffled_history,
                    "shuffledCard": p.shuffled_card,
                    "shuffledRetry": p.shuffled_retry,
                    "graduatedAt": p.graduated_at
                }),
            );
        }
    }
    for (book, id) in &s.prefs.quick_positions {
        result.insert(format!("quick:{book}"), json!(id));
    }
    result
}

fn diff(current: &Records, base: &Cursor) -> Records {
    let mut changes = Records::new();
    for (k, v) in current {
        if base.hashes.get(k) != Some(&hash(v)) {
            changes.insert(k.clone(), v.clone());
        }
    }
    for k in base.hashes.keys() {
        if !k.starts_with("book:") && !k.starts_with("anki:") && !current.contains_key(k) {
            changes.insert(k.clone(), Value::Null);
        }
    }
    changes
}
fn remember(cursor: &mut Cursor, changes: &Records) {
    for (k, v) in changes {
        if v.is_null() {
            cursor.hashes.remove(k);
        } else {
            cursor.hashes.insert(k.clone(), hash(v));
        }
    }
}

impl Core {
    // Validate and assemble one transactional write. Never accept raw SQL,
    // paths, settings, connection details or a replacement database.
    fn sync_batch(&self, changes: Records) -> Result<WriteBatch> {
        let mut batch = WriteBatch::default();
        if changes.is_empty() {
            return Ok(batch);
        }
        let mut prefs = self.data.prefs.clone();
        let mut personal = BTreeMap::new();
        let mut progress = BTreeMap::new();
        let mut reset_books = HashSet::new();
        let mut words: HashSet<_> = self
            .data
            .books
            .iter()
            .flat_map(|b| b.words.iter().map(|w| (&b.id, &w.key)))
            .collect();
        let mut other = Records::new();
        for (name, value) in changes {
            if let Some(id) = name.strip_prefix("book:") {
                let b: Book = if value.get("format").is_some() {
                    crate::book_format::read(value).map_err(|_| invalid())?
                } else {
                    decode(value)?
                };
                if b.id != id
                    || Uuid::parse_str(id).is_err()
                    || b.words.is_empty()
                    || self.book(id).is_ok()
                {
                    return Err(invalid());
                }
                let mut keys = HashSet::new();
                for w in &b.words {
                    if w.entry.note.is_some()
                        || w.key.is_empty()
                        || key_of(&w.entry.word) != w.key
                        || !keys.insert(&w.key)
                        || Uuid::parse_str(&w.id).is_err()
                    {
                        return Err(invalid());
                    }
                }
                prefs.order.push(id.to_owned());
                if prefs.active.is_empty() {
                    prefs.active = id.to_owned();
                }
                batch.books.push(b);
            } else {
                other.insert(name, value);
            }
        }
        for b in &mut batch.books {
            if let Some(history) = other.remove(&format!("anki:{}", b.id)) {
                let mut history: BTreeMap<String, Vec<i64>> = decode(history)?;
                for w in &mut b.words {
                    w.entry.anki = history.remove(&w.id);
                }
                if !history.is_empty() {
                    return Err(invalid());
                }
            }
        }
        for b in &batch.books {
            words.extend(b.words.iter().map(|w| (&b.id, &w.key)));
        }
        let keys: HashSet<_> = words.iter().map(|(_, k)| k.as_str()).collect();
        for (name, value) in other {
            let (kind, key) = name.split_once(':').ok_or_else(invalid)?;
            match kind {
                "note" | "definition" | "cut" => {
                    if !keys.contains(key) {
                        return Err(invalid());
                    }
                    let p = personal
                        .entry(key.to_owned())
                        .or_insert_with(|| self.personal(key));
                    match kind {
                        "note" => p.note = Some(decode(value)?),
                        "definition" => p.definition = Some(decode(value)?),
                        _ => p.cut = flag(value)?,
                    }
                }
                "quick" => {
                    let book = self
                        .data
                        .books
                        .iter()
                        .chain(&batch.books)
                        .find(|b| b.id == key)
                        .ok_or_else(invalid)?;
                    if value.is_null() {
                        prefs.quick_positions.remove(key);
                    } else {
                        let id: String = decode(value)?;
                        if !book.words.iter().any(|w| w.id == id) {
                            return Err(invalid());
                        }
                        prefs.quick_positions.insert(key.to_owned(), id);
                    }
                }
                "star" | "study" => {
                    let (book, key) = key.split_once(':').ok_or_else(invalid)?;
                    let pair = (book.to_owned(), key.to_owned());
                    if !words.contains(&(&pair.0, &pair.1)) {
                        return Err(invalid());
                    }
                    if kind == "study" && value.is_null() {
                        reset_books.insert(book.to_owned());
                        progress.retain(|(b, _), _| b != book);
                        continue;
                    }
                    let p = progress
                        .entry(pair)
                        .or_insert_with(|| self.progress(book, key));
                    if kind == "star" {
                        p.star = flag(value)?;
                    } else {
                        let has_shuffled = value.get("shuffledHistory").is_some()
                            || value.get("shuffledCard").is_some()
                            || value.get("shuffledRetry").is_some()
                            || value.get("graduatedAt").is_some();
                        let incoming: Progress = decode(value)?;
                        if incoming.history.len() < p.history.len()
                            || p.history.iter().zip(&incoming.history).any(|(a, b)| {
                                a.id != b.id || a.at != b.at || a.practice != b.practice
                            })
                        {
                            return Err(invalid());
                        }
                        if let Some(card) = &incoming.card {
                            due_ms(card).map_err(|_| invalid())?;
                        }
                        p.history = incoming.history;
                        p.card = incoming.card;
                        p.retry = incoming.retry;
                        if has_shuffled {
                            if incoming.shuffled_history.len() < p.shuffled_history.len()
                                || p.shuffled_history.iter().zip(&incoming.shuffled_history).any(
                                    |(a, b)| a.id != b.id || a.at != b.at || a.practice != b.practice,
                                )
                            {
                                return Err(invalid());
                            }
                            if let Some(card) = &incoming.shuffled_card {
                                due_ms(card).map_err(|_| invalid())?;
                            }
                            p.shuffled_history = incoming.shuffled_history;
                            p.shuffled_card = incoming.shuffled_card;
                            p.shuffled_retry = incoming.shuffled_retry;
                            p.graduated_at = incoming.graduated_at;
                        }
                    }
                }
                _ => return Err(invalid()),
            }
        }
        if prefs != self.data.prefs {
            batch.prefs = Some(prefs);
        }
        batch.personal = personal.into_iter().collect();
        batch.progress = progress.into_iter().map(|((b, k), p)| (b, k, p)).collect();
        batch.reset_progress = reset_books.into_iter().collect();
        Ok(batch)
    }

    pub(super) fn sync_now(&mut self, target: Target, profile: Uuid) -> Result<Value> {
        if profile != self.profile.id {
            return Err(error("profile_mismatch", "同步编号与当前用户不符"));
        }
        if self.session.is_some() {
            return Err(error("study_active", "请先结束背诵再同步"));
        }
        // A native caller may already be running a Tokio executor.
        std::thread::scope(|s| {
            s.spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| storage(e.to_string()))?;
                runtime.block_on(async {
                    tokio::time::timeout(Duration::from_secs(120), async {
                        let (id, remote) = target.connect().await?;
                        let result = self.exchange(&id, &remote).await;
                        remote.close().await;
                        result
                    })
                    .await
                    .map_err(|_| error("sync_timeout", "同步超时，请重试"))?
                })
            })
            .join()
            .map_err(|_| error("sync_failed", "同步线程异常"))?
        })
    }

    async fn exchange(&mut self, target: &str, remote: &Remote) -> Result<Value> {
        let saved: Option<String> = self
            .store
            .db
            .query_row(
                "SELECT state FROM sync_state WHERE target=?1",
                [target],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| storage(e.to_string()))?;
        let mut cursor: Cursor = match saved.as_deref() {
            Some(s) => serde_json::from_str(s).map_err(|_| invalid())?,
            None => Cursor::default(),
        };
        let profile = self.profile.id;
        let marker = |seq: u64| format!("lexledger-{profile}-{seq:016}.json");
        let blob = |id: Uuid| format!("lexledger-{profile}-{id}.json.gz");
        let check_local = || {
            if self.store.current_revision().map_err(storage)? != self.data.revision {
                return Err(error(
                    "sync_stale",
                    "当前用户数据已被其他窗口修改，请重新打开后同步",
                ));
            }
            Ok(())
        };
        check_local()?;
        let local = records(&self.data, &cursor);
        let mut outgoing = diff(&local, &cursor);
        if cursor.sequence > 0 {
            let head = remote
                .get(&marker(cursor.sequence), 2048)
                .await?
                .ok_or_else(invalid)?;
            if digest(&head) != cursor.head {
                return Err(invalid());
            }
        }
        let mut incoming = Records::new();
        let mut budget = MAX_RAW;
        let mut downloaded = 0;
        let initial = cursor.sequence;
        loop {
            let seq = cursor.sequence.checked_add(1).ok_or_else(invalid)?;
            let Some(bytes) = remote.get(&marker(seq), 2048).await? else {
                break;
            };
            let c: Commit = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
            if c.version != 1
                || c.profile != profile
                || c.sequence != seq
                || c.parent != cursor.head
            {
                return Err(invalid());
            }
            let data = remote
                .get(&blob(c.blob), MAX_PACK)
                .await?
                .ok_or_else(invalid)?;
            if digest(&data) != c.checksum {
                return Err(invalid());
            }
            downloaded += data.len();
            incoming.extend(unpack(&data, &mut budget)?);
            cursor.head = digest(&bytes);
            cursor.sequence = seq;
        }
        // A field that returned to its common baseline cannot conflict.
        incoming.retain(|k, v| cursor.hashes.get(k).cloned() != (!v.is_null()).then(|| hash(v)));
        for (key, value) in &incoming {
            if let Some(v) = outgoing.get(key) {
                if v != value {
                    return Err(error(
                        "sync_conflict",
                        format!("两端同时修改了 {key}，已保留各自数据，请核对后重试"),
                    ));
                }
                outgoing.remove(key);
            }
        }
        remember(&mut cursor, &incoming);
        incoming.retain(|key, value| local.get(key).unwrap_or(&Value::Null) != value);
        let received = incoming.len();
        let batch = self.sync_batch(incoming)?;
        let pulled = cursor.sequence - initial;
        check_local()?;
        let mut uploaded = 0;
        if !outgoing.is_empty() {
            let data = pack(&outgoing)?;
            uploaded = data.len();
            let c = Commit {
                version: 1,
                profile,
                sequence: cursor.sequence.checked_add(1).ok_or_else(invalid)?,
                parent: cursor.head.clone(),
                blob: Uuid::new_v4(),
                checksum: digest(&data),
            };
            let bytes = serde_json::to_vec(&c).map_err(|_| invalid())?;
            remote.publish(&blob(c.blob), data).await?;
            remote.publish(&marker(c.sequence), bytes.clone()).await?;
            cursor.head = digest(&bytes);
            cursor.sequence = c.sequence;
            remember(&mut cursor, &outgoing);
        }
        let state = serde_json::to_string(&cursor).map_err(|_| invalid())?;
        if saved.as_deref() != Some(&state) {
            self.data.revision = self
                .store
                .save_with_sync(self.data.revision, &batch, now(), Some((target, &state)))
                .map_err(storage)?;
            if received > 0 {
                self.data = self.store.load().map_err(storage)?;
            }
        }
        Ok(
            json!({"sequence":cursor.sequence,"pulled":pulled,"received":received,"sent":outgoing.len(),"uploadedBytes":uploaded,"downloadedBytes":downloaded}),
        )
    }
}
fn flag(v: Value) -> Result<bool> {
    match v {
        Value::Null => Ok(false),
        Value::Bool(true) => Ok(true),
        _ => Err(invalid()),
    }
}
