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
};

type Records = BTreeMap<String, Value>;
const MAX_RAW: usize = 64 * 1024 * 1024;
const LIBRARY: &str = "lexledger-library-v1.json";

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    Local,
    Cloud,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    token: String,
    choice: Choice,
}

pub(super) enum Mode {
    Legacy,
    Review {
        decision: Option<Decision>,
        startup: bool,
        background: bool,
    },
}

#[derive(Serialize, Deserialize, Default)]
struct Cursor {
    sequence: u64,
    head: String,
    hashes: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    library: Option<Uuid>,
}
#[derive(Serialize, Deserialize)]
struct Commit {
    version: u8,
    profile: Uuid,
    sequence: u64,
    parent: String,
    blob: Uuid,
    checksum: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    modified_ms: Option<i64>,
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

// Book documents are immutable once published. A local-only book deletion
// must not look like a request to reset that book on every other device.
fn locally_removed(snapshot: &Snapshot, base: &Cursor) -> HashSet<String> {
    let present: HashSet<_> = snapshot.books.iter().map(|b| b.id.as_str()).collect();
    base.hashes
        .keys()
        .filter_map(|key| key.strip_prefix("book:"))
        .filter(|id| !present.contains(id))
        .map(str::to_owned)
        .collect()
}

fn belongs_to_removed_book(name: &str, removed: &HashSet<String>) -> bool {
    matches!(name.split_once(':'), Some(("study" | "star" | "quick", tail))
        if removed.contains(tail.split(':').next().unwrap_or_default()))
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

fn extends_history(local: &[Log], remote: &[Log]) -> bool {
    local.len() <= remote.len()
        && local
            .iter()
            .zip(remote)
            .all(|(a, b)| a.id == b.id && a.at == b.at && a.practice == b.practice)
}

impl Core {
    // Validate and assemble one transactional write. Never accept raw SQL,
    // paths, settings, connection details or a replacement database.
    fn sync_batch(&self, changes: Records, accept_replacement: bool) -> Result<WriteBatch> {
        let mut batch = WriteBatch::default();
        if changes.is_empty() {
            return Ok(batch);
        }
        let mut prefs = self.data.prefs.clone();
        let mut personal = BTreeMap::new();
        let mut progress = BTreeMap::new();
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
                    let p = progress
                        .entry(pair.clone())
                        .or_insert_with(|| self.progress(book, key));
                    if kind == "star" {
                        p.star = flag(value)?;
                    } else if value.is_null() {
                        // A study tombstone covers only this word. Stars have
                        // their own sync records, and other words may be newer.
                        batch.reset_reviews.insert(pair);
                        *p = Progress {
                            star: p.star,
                            ..Default::default()
                        };
                    } else {
                        let has_shuffled = value.get("shuffledHistory").is_some()
                            || value.get("shuffledCard").is_some()
                            || value.get("shuffledRetry").is_some()
                            || value.get("graduatedAt").is_some();
                        let incoming: Progress = decode(value)?;
                        if !extends_history(&p.history, &incoming.history)
                            || (has_shuffled
                                && !extends_history(
                                    &p.shuffled_history,
                                    &incoming.shuffled_history,
                                ))
                        {
                            if !accept_replacement {
                                return Err(error(
                                    "sync_history_conflict",
                                    "两端打卡记录不同，请选择要保留的版本",
                                ));
                            }
                            batch.reset_reviews.insert(pair);
                        }
                        if let Some(card) = &incoming.card {
                            due_ms(card).map_err(|_| invalid())?;
                        }
                        p.history = incoming.history;
                        p.card = incoming.card;
                        p.retry = incoming.retry;
                        if has_shuffled {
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
        Ok(batch)
    }
}
pub(super) fn run(
    db: &mut impl Access,
    target: Target,
    expected: Option<Uuid>,
    directory: Option<String>,
    mode: Mode,
    defer_incoming: bool,
) -> Result<Value> {
    let background = matches!(
        mode,
        Mode::Review {
            background: true,
            decision: None,
            startup: false
        }
    );
    let (local_profile, shared, pool) = db.with(|c| {
        if expected.is_some_and(|id| id != c.profile.id) {
            return Err(error("profile_mismatch", "同步编号与当前用户不符"));
        }
        if c.session.is_some() && !background {
            return Err(error("study_active", "请先结束背诵再同步"));
        }
        Ok((
            c.profile.id,
            matches!(mode, Mode::Review { .. }) && c.profile.id == c.default_profile.id,
            c.connections.clone(),
        ))
    })?;
    let seconds = if background
        || matches!(
            mode,
            Mode::Review {
                startup: true,
                decision: None,
                ..
            }
        ) {
        15
    } else {
        120
    };
    cloud::run(seconds, async move {
        let location = directory
            .as_deref()
            .map(remote::Location::Sync)
            .unwrap_or(remote::Location::Legacy);
        let (id, remote) = pool.connect(&target, location).await?;
        let result = exchange(
            db,
            &id,
            &remote,
            mode,
            local_profile,
            shared,
            background && defer_incoming,
        )
        .await;
        if result.is_err() {
            pool.forget(&target);
        }
        result
    })
}

async fn exchange(
    db: &mut impl Access,
    target: &str,
    remote: &Remote,
    mode: Mode,
    local_profile: Uuid,
    shared: bool,
    defer_incoming: bool,
) -> Result<Value> {
    let read_cursor = |c: &Core| -> Result<Option<String>> {
        c.store
            .db
            .query_row(
                "SELECT state FROM sync_state WHERE target=?1",
                [target],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| storage(e.to_string()))
    };
    let saved = db.with(|c| read_cursor(c))?;
    let mut cursor: Cursor = match saved.as_deref() {
        Some(s) => serde_json::from_str(s).map_err(|_| invalid())?,
        None => Cursor::default(),
    };
    // Fresh installs have different local UUIDs. Bind the default library
    // to the directory only when its owner confirms the first upload.
    let mut create_library = false;
    let profile = if shared {
        match remote.get(LIBRARY, 512).await? {
            Some(bytes) => {
                let id: Uuid = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
                if id.is_nil()
                    || cursor.library.is_some_and(|known| known != id)
                    || (cursor.sequence > 0 && cursor.library.is_none() && local_profile != id)
                {
                    return Err(error(
                        "sync_library",
                        "云端目录已关联其他存档，请检查同步目录",
                    ));
                }
                cursor.library = Some(id);
                id
            }
            None if cursor.library.is_some() => return Err(invalid()),
            None => {
                create_library = true;
                local_profile
            }
        }
    } else {
        cursor.library.unwrap_or(local_profile)
    };
    let marker = |seq: u64| format!("lexledger-{profile}-{seq:016}.json");
    let blob = |id: Uuid| format!("lexledger-{profile}-{id}.json.gz");

    let check_local = |c: &Core| -> Result<()> {
        if c.profile.id != local_profile
            || c.store.current_revision().map_err(storage)? != c.data.revision
            || read_cursor(c)? != saved
        {
            return Err(error("sync_stale", "本地数据或同步进度变化，请重试"));
        }
        Ok(())
    };
    // Snapshot only the records needed for this exchange. A network wait
    // must not delay a local answer, annotation or quick-browse action.
    let (revision, local, removed, modified) = db.with(|c| {
        check_local(c)?;
        let at: Option<i64> = c
            .store
            .db
            .query_row(
                "SELECT updated_at FROM change_log ORDER BY rowid DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| storage(e.to_string()))?;
        Ok((
            c.data.revision,
            records(&c.data, &cursor),
            locally_removed(&c.data, &cursor),
            at,
        ))
    })?;
    let check_revision = |c: &Core| -> Result<()> {
        check_local(c)?;
        if c.data.revision != revision {
            return Err(error("sync_stale", "本地有新改动，稍后重新检查"));
        }
        Ok(())
    };
    let mut outgoing = diff(&local, &cursor);
    outgoing.retain(|key, _| !belongs_to_removed_book(key, &removed));
    let local_hash = if matches!(mode, Mode::Review { .. }) {
        let mut state = Cursor {
            hashes: cursor.hashes.clone(),
            ..Default::default()
        };
        remember(&mut state, &outgoing);
        digest(&serde_json::to_vec(&state.hashes).map_err(|_| invalid())?)
    } else {
        String::new()
    };
    let mut published_ms = None;
    if cursor.sequence > 0 {
        let head = remote
            .get(&marker(cursor.sequence), 2048)
            .await?
            .ok_or_else(invalid)?;
        if digest(&head) != cursor.head {
            return Err(invalid());
        }
        published_ms = serde_json::from_slice::<Commit>(&head)
            .map_err(|_| invalid())?
            .modified_ms;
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
        if c.version != 1 || c.profile != profile || c.sequence != seq || c.parent != cursor.head {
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
        published_ms = c.modified_ms;
        incoming.extend(unpack(&data, &mut budget)?);
        cursor.head = digest(&bytes);
        cursor.sequence = seq;
    }
    // A field that returned to its common baseline cannot conflict.
    incoming.retain(|k, v| cursor.hashes.get(k).cloned() != (!v.is_null()).then(|| hash(v)));
    remember(&mut cursor, &incoming);
    incoming.retain(|key, value| {
        if belongs_to_removed_book(key, &removed) {
            return false;
        }
        if outgoing.get(key) == Some(value) {
            outgoing.remove(key);
            return false;
        }
        true
    });
    if !incoming.is_empty() && (defer_incoming || db.with(|c| Ok(c.session.is_some()))?) {
        return Ok(json!({"status":"deferred","received":0,"sent":0,"deferred":outgoing.len()}));
    }
    let mut conflicts: Vec<_> = incoming
        .keys()
        .filter(|k| outgoing.contains_key(*k))
        .cloned()
        .collect();
    let mut accept_replacement = false;
    let mut deferred = 0;
    let mut local_time: Option<i64> = None;
    let mut cloud_time = None;
    let mut newer = "unknown";
    if let Mode::Review {
        decision,
        startup,
        background,
    } = mode
    {
        let cloud_hash = digest(&serde_json::to_vec(&cursor.hashes).map_err(|_| invalid())?);
        if local_hash != cloud_hash {
            local_time = modified;
            if cursor.sequence > 0 {
                cloud_time = remote
                    .modified_ms(&marker(cursor.sequence))
                    .await
                    .or(published_ms);
            }
            // Timestamps help the user choose. Clock skew cannot authorize
            // overwriting unsynced work on either side.
            newer = match (local_time, cloud_time) {
                (_, None) if cursor.sequence == 0 => "local",
                (None, Some(_)) if local.is_empty() => "cloud",
                (Some(a), Some(b)) if a > b => "local",
                (Some(a), Some(b)) if a < b => "cloud",
                (Some(_), Some(_)) => "same",
                _ => "unknown",
            };
        }
        // A peer may have chosen a different history or restarted a book
        // since our last pull. Such replacements also require a choice.
        db.with(|c| {
            check_revision(c)?;
            for (name, value) in &incoming {
                if value.is_null() || outgoing.contains_key(name) {
                    continue;
                }
                let Some((book, key)) = name.strip_prefix("study:").and_then(|s| s.split_once(':'))
                else {
                    continue;
                };
                let Some(previous) = c.data.progress.get(&(book.to_owned(), key.to_owned())) else {
                    continue;
                };
                let next: Progress = decode(value.clone())?;
                if !extends_history(&previous.history, &next.history)
                    || (value.get("shuffledHistory").is_some()
                        && !extends_history(&previous.shuffled_history, &next.shuffled_history))
                {
                    conflicts.push(name.clone());
                    outgoing.insert(
                        name.clone(),
                        local.get(name).cloned().unwrap_or(Value::Null),
                    );
                }
            }
            Ok(())
        })?;
        // Only a background pass against an already checked directory
        // may publish automatically. Never turn a stale choice into consent.
        let automatic =
            background && !startup && decision.is_none() && saved.is_some() && conflicts.is_empty();
        if local_hash != cloud_hash && !outgoing.is_empty() && !automatic {
            // Re-fetch the head and re-hash both snapshots on every choice.
            // A stale dialog can never authorize a different upload.
            let token = hash(&json!([
                target,
                profile,
                revision,
                cursor.head,
                local_hash,
                cloud_hash
            ]));
            db.with(|c| check_revision(c))?;
            match decision.filter(|d| d.token == token).map(|d| d.choice) {
                Some(Choice::Local) => {
                    for key in &conflicts {
                        incoming.remove(key);
                    }
                }
                Some(Choice::Cloud) if !conflicts.is_empty() => {
                    accept_replacement = true;
                    deferred = outgoing.len() - conflicts.len();
                    outgoing.clear();
                }
                _ => {
                    return Ok(json!({
                        "status":if conflicts.is_empty() { "confirm" } else { "conflict" },
                        "token":token, "localModifiedMs":local_time, "cloudModifiedMs":cloud_time,
                        "newer":newer, "emptyCloud":cursor.sequence == 0,
                        "localChanges":outgoing.len(), "cloudChanges":incoming.len(),
                        "conflicts":conflicts.len(), "sent":0, "received":0
                    }));
                }
            }
        }
    } else if let Some(key) = conflicts.first() {
        return Err(error(
            "sync_conflict",
            format!("两端同时修改了 {key}，已保留各自数据，请核对后重试"),
        ));
    }
    let received = incoming.len();
    let batch = db.with(|c| {
        check_revision(c)?;
        c.sync_batch(incoming, accept_replacement)
    })?;
    let pulled = cursor.sequence - initial;

    let mut uploaded = 0;
    if !outgoing.is_empty() {
        let data = pack(&outgoing)?;
        if create_library {
            remote
                .publish(
                    LIBRARY,
                    serde_json::to_vec(&profile).map_err(|_| invalid())?,
                )
                .await?;
            cursor.library = Some(profile);
        }
        uploaded = data.len();
        let c = Commit {
            version: 1,
            profile,
            sequence: cursor.sequence.checked_add(1).ok_or_else(invalid)?,
            parent: cursor.head.clone(),
            blob: Uuid::new_v4(),
            checksum: digest(&data),
            modified_ms: Some(now()),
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
        db.with(|c| {
            // If a newer local answer was recorded during upload, only
            // advance the published baseline. The next diff includes it.
            if received > 0 {
                check_revision(c)?;
                if c.session.is_some() {
                    return Err(error("study_active", "学习结束后再接收云端变更"));
                }
            } else {
                check_local(c)?
            }
            c.data.revision = c
                .store
                .save_with_sync(c.data.revision, &batch, now(), Some((target, &state)))
                .map_err(storage)?;
            if received > 0 {
                c.data = c.store.load().map_err(storage)?;
            }
            Ok(())
        })?;
    }
    Ok(
        json!({"status":if received == 0 && outgoing.is_empty() { "equal" } else { "synced" },
                "localModifiedMs":local_time,"cloudModifiedMs":cloud_time,"newer":newer,
                "sequence":cursor.sequence,"pulled":pulled,"received":received,"sent":outgoing.len(),
                "deferred":deferred,"uploadedBytes":uploaded,"downloadedBytes":downloaded}),
    )
}
fn flag(v: Value) -> Result<bool> {
    match v {
        Value::Null => Ok(false),
        Value::Bool(true) => Ok(true),
        _ => Err(invalid()),
    }
}
