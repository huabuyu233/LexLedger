//! A foreground word followed by a rolling, cancellable look-ahead.
//! Only known paths and digests from the bundled index can be fetched.
use super::{
    remote::{Location, Pool, Target},
    *,
};
use crate::audio::{indexed_clip, RemoteClip};
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::PathBuf, sync::mpsc, time::Duration};

pub(super) struct Playback {
    pub owner: String,
    job: tokio::task::JoinHandle<()>,
}
impl Drop for Playback {
    fn drop(&mut self) {
        self.job.abort();
    }
}

fn valid(clip: &RemoteClip, bytes: &[u8]) -> bool {
    bytes.len() == clip.size
        && Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
            == clip.hash
}

fn cached(path: &Path, clip: &RemoteClip) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == clip.size as u64)
        && fs::read(path).is_ok_and(|data| valid(clip, &data))
}

fn save(path: &Path, clip: &RemoteClip, bytes: &[u8]) -> Option<()> {
    if !valid(clip, bytes) {
        return None;
    }
    let parent = path.parent()?;
    fs::create_dir_all(parent).ok()?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).ok()?;
    tmp.write_all(bytes).ok()?;
    tmp.persist(path).ok()?;
    Some(())
}

async fn fetch(
    pool: Pool,
    target: Target,
    directory: String,
    root: PathBuf,
    clips: Vec<Option<RemoteClip>>,
    reply: mpsc::Sender<Value>,
) {
    let mut connection = None;
    let mut reply = Some(reply);
    for clip in clips {
        let Some(clip) = clip else {
            if let Some(tx) = reply.take() {
                let _ = tx.send(json!({}));
            }
            continue;
        };
        let path = root.join(format!("{}.mp3", clip.id));
        let mut ready = cached(&path, &clip);
        if !ready {
            let request = async {
                if connection.is_none() {
                    let (_, remote) = pool.connect(&target, Location::Browse(&directory)).await?;
                    connection = Some(remote);
                }
                connection
                    .as_ref()
                    .unwrap()
                    .get(&clip.path, clip.size)
                    .await
            };
            match tokio::time::timeout(Duration::from_secs(8), request).await {
                Ok(Ok(Some(bytes))) => ready = save(&path, &clip, &bytes).is_some(),
                Ok(Ok(None)) => {}
                _ => {
                    pool.forget(&target);
                    return;
                }
            }
        }
        if let Some(tx) = reply.take() {
            let _ = tx.send(if ready {
                json!({"path":path})
            } else {
                json!({})
            });
        }
        tokio::task::yield_now().await;
    }
}

pub(super) fn play(
    db: &mut impl Access,
    owner: String,
    target: Target,
    directory: String,
    book_id: String,
    word_id: String,
) -> Result<Value> {
    if directory.trim().is_empty() {
        return Ok(json!({}));
    }
    let rt = cloud::runtime()?;
    let (tx, rx) = mpsc::channel();
    db.with(|core| {
        let book = core.book(&book_id)?;
        let current = core.word_index(book, &word_id)?;
        let mut positions = vec![current];
        if let Some(session) = core.session.as_ref().filter(|s| s.book_id == book_id) {
            positions.extend(
                session
                    .queue
                    .iter()
                    .filter(|task| task.index != current)
                    .take(20)
                    .map(|task| task.index),
            );
        } else if let Some(quick) = &core.quick_index {
            positions.extend(
                quick
                    .upcoming(&book_id, core.data.revision, current)
                    .iter()
                    .take(20)
                    .copied(),
            );
        }
        let clips = positions
            .into_iter()
            .map(|i| indexed_clip(&core.lexicon, &book.words[i], &core.data.prefs.accent))
            .collect();
        let root = core
            .primary
            .parent()
            .unwrap_or(Path::new("."))
            .join("pronunciation-cache");
        core.playback = None;
        let job = rt.spawn(fetch(
            core.connections.clone(),
            target,
            directory,
            root,
            clips,
            tx,
        ));
        core.playback = Some(Playback { owner, job });
        Ok(())
    })?;
    Ok(rx
        .recv_timeout(Duration::from_secs(9))
        .unwrap_or_else(|_| json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_corrupt_downloads_and_cache_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.mp3");
        let clip = RemoteClip {
            id: "sample".into(),
            path: "audio/test.mp3".into(),
            hash: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            size: 3,
        };
        assert!(save(&path, &clip, b"bad").is_none());
        assert!(!path.exists());
        save(&path, &clip, b"abc").unwrap();
        assert!(cached(&path, &clip));
        fs::write(&path, b"bad").unwrap();
        assert!(!cached(&path, &clip));
    }

    #[test]
    fn release_index_only_plays_matched_builtin_readings() {
        let dir = tempfile::tempdir().unwrap();
        let lexicon = Lexicon::ensure(&dir.path().join("lex.db")).unwrap();
        let mut word = Word {
            key: "bass".into(),
            ..Default::default()
        };
        let first = indexed_clip(&lexicon, &word, "us").unwrap();
        word.entry.us = Some("/beɪs/".into());
        let second = indexed_clip(&lexicon, &word, "us").unwrap();
        assert_ne!(first.id, second.id);
        word.entry.us = Some("/bʊk/".into());
        assert!(indexed_clip(&lexicon, &word, "us").is_none());
        word.entry.us = None;
        word.key = "lexledger-unlisted-xyz".into();
        assert!(indexed_clip(&lexicon, &word, "us").is_none());
    }
}
