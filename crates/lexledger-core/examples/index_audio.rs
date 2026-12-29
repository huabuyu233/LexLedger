//! Offline builder for Reza2kn/wiktionary-ipa-audio-en. No network or user DB.
use lexledger_core::{
    audio::{ipa_key, AudioIndex},
    lexicon::Lexicon,
    model::stable_id,
};
use rusqlite::{params, Connection};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{BufRead, BufReader},
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Row {
    file_name: String,
    audio_id: String,
    word: String,
    ipa: String,
    lang_code: String,
    audio_tags: Vec<String>,
    ipa_tags: Vec<String>,
    audio_url: String,
    source_page: String,
}

const US: &[&str] = &[
    "US",
    "General-American",
    "California",
    "Northern-California",
    "Midwestern-US",
    "Texas",
    "New-Jersey",
    "Southern-US",
    "New-York",
    "New-York-City",
    "New-England",
    "Northern-US",
    "Louisiana",
];
const UK: &[&str] = &[
    "UK",
    "Southern-England",
    "Received-Pronunciation",
    "London",
    "England",
    "Scotland",
    "Northern-England",
    "British",
];
const OTHER: &[&str] = &[
    "Australia",
    "Australian",
    "Canada",
    "Philippines",
    "India",
    "Indian-English",
    "New-Zealand",
    "South-Africa",
    "Pakistan",
];
const EXCLUDE: &[&str] = &[
    "archaic",
    "obsolete",
    "rare",
    "dialectal",
    "dated",
    "nonstandard",
    "uncommon",
];

fn has(tags: &[String], group: &[&str]) -> bool {
    tags.iter().any(|t| group.contains(&t.as_str()))
}

fn accent(row: &Row) -> Option<&'static str> {
    let a = &row.audio_tags;
    let i = &row.ipa_tags;
    if row.lang_code != "en" || has(a, EXCLUDE) || has(i, EXCLUDE) || has(a, OTHER) {
        return None;
    }
    match (has(a, US), has(a, UK)) {
        (true, false) if has(i, US) || !(has(i, UK) || has(i, OTHER)) => Some("us"),
        (false, true) if has(i, UK) || !(has(i, US) || has(i, OTHER)) => Some("uk"),
        _ => None,
    }
}

fn words(db: &Connection, lexicon: &Lexicon) -> Result<HashMap<String, String>> {
    let mut add_word = db.prepare("INSERT INTO words VALUES(?1,?2)")?;
    let mut add_reading = db.prepare("INSERT INTO readings VALUES(?1,?2,?3,?4,?5,?6)")?;
    let mut ids = HashMap::new();
    for word in lexicon.headwords()? {
        let id = stable_id("global-word", &word);
        add_word.execute(params![id, word])?;
        let entry = lexicon.lookup(&word)?;
        for (accent, reading) in [("us", entry.us), ("uk", entry.uk)] {
            if let Some(r) = reading.or(entry.neutral.clone()) {
                for (n, ipa) in r.ipa.split('、').enumerate() {
                    add_reading.execute(params![id, accent, n + 1, ipa, ipa_key(ipa), r.source])?;
                }
            }
        }
        ids.insert(word, id);
    }
    Ok(ids)
}

fn recordings(db: &Connection, base: &Path, ids: &HashMap<String, String>) -> Result<()> {
    let mut files: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    for line in BufReader::new(fs::File::open(base.join("metadata.jsonl"))?).lines() {
        let row: Row = serde_json::from_str(&line?)?;
        let id = &row.audio_id;
        if id.len() != 32
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
            || row.file_name != format!("audio/{}/{id}.mp3", &id[..2])
        {
            return Err(format!("Unexpected dataset path: {}", row.file_name).into());
        }
        files.entry(row.file_name.clone()).or_default().push(row);
    }
    if files.is_empty() {
        return Err("No recordings".into());
    }
    let mut add_audio =
        db.prepare("INSERT INTO audio VALUES(?1,?2,?3,0) ON CONFLICT(audio_uuid) DO NOTHING")?;
    let mut add_file = db.prepare("INSERT INTO files VALUES(?1,?2,?3)")?;
    let mut add_match = db.prepare(
        "INSERT INTO recordings VALUES(?1,?2,?3,?4,?5,?6)
        ON CONFLICT(word_uuid,accent,ipa_key,audio_uuid) DO NOTHING",
    )?;
    let mut labels: HashMap<String, HashSet<(String, Option<&str>)>> = HashMap::new();
    for (path, rows) in files {
        let data = fs::read(base.join(&path))?;
        let hash: String = Sha256::digest(&data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let uuid = stable_id("audio-sha256", &hash);
        add_audio.execute(params![uuid, hash, data.len()])?;
        add_file.execute(params![path, uuid, rows[0].audio_url])?;
        let tags = labels.entry(uuid.clone()).or_default();
        for r in rows {
            let key = ipa_key(&r.ipa);
            let a = accent(&r);
            tags.insert((key.clone(), a));
            if let (Some(id), Some(dialect)) = (ids.get(&r.word), a) {
                if !key.is_empty() {
                    add_match.execute(params![id, dialect, key, uuid, path, r.source_page])?;
                }
            }
        }
    }
    // Check all labels of identical content, including rows outside our lexicon.
    let mut mark = db.prepare("UPDATE audio SET ambiguous=1 WHERE audio_uuid=?1")?;
    for (uuid, labels) in labels {
        if labels.len() > 1 {
            mark.execute([uuid])?;
        }
    }
    db.execute(
        "DELETE FROM recordings WHERE audio_uuid IN
        (SELECT audio_uuid FROM audio WHERE ambiguous=1)",
        [],
    )?;
    Ok(())
}

fn build(base: &Path, output: &Path) -> Result<()> {
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if output.exists() {
        AudioIndex::open(output)?; // Never replace an unrelated database.
    }
    let work = tempfile::tempdir_in(parent)?;
    let lexicon = Lexicon::ensure(&work.path().join("lexicon.db"))?;
    let temp = tempfile::NamedTempFile::new_in(parent)?;
    let mut db = Connection::open(temp.path())?;
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;")?;
    let tx = db.transaction()?;
    tx.execute_batch(include_str!("../src/audio.sql"))?;
    let ids = words(&tx, &lexicon)?;
    eprintln!("Indexed {} headwords. Checking MP3 files...", ids.len());
    recordings(&tx, base, &ids)?;
    tx.commit()?;
    let check: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if check != "ok" || db.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err(format!("Index integrity check failed: {check}").into());
    }
    for table in [
        "words",
        "readings",
        "files",
        "audio",
        "recordings",
        "matches",
    ] {
        let count: i64 =
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?;
        println!("{table}: {count}");
        if count == 0 {
            return Err(format!("Empty {table}").into());
        }
    }
    db.close().map_err(|(_, e)| e)?;
    drop(AudioIndex::open(temp.path())?);
    temp.as_file().sync_all()?;
    temp.persist(output)?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("Usage: index_audio DATASET_DIR OUTPUT.sqlite".into());
    }
    build(Path::new(&args[0]), Path::new(&args[1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    #[ignore = "requires the local Wiktionary data and generated index"]
    fn local_multi_pronunciation() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../单词发音");
        let index = AudioIndex::open(&root.join("发音索引.sqlite"))?;
        let default = index.lookup("bass", "us", None)?.unwrap();
        let id = stable_id("global-word", "bass");
        assert_eq!(default, index.by_id(&id, "us", Some("/bæs/"))?.unwrap());
        let other = index.lookup("bass", "us", Some("[beɪs]"))?.unwrap();
        assert_ne!(default.audio_uuid, other.audio_uuid);
        assert!(index.lookup("bass", "us", Some("/bʊk/"))?.is_none());
        for clip in [default, other] {
            let data = fs::read(root.join("wiktionary-ipa-audio-en").join(clip.path))?;
            let hash: String = Sha256::digest(data)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(hash, clip.sha256);
            assert_eq!(stable_id("audio-sha256", &hash), clip.audio_uuid);
        }
        Ok(())
    }

    #[test]
    fn identical_files_share_an_id_and_conflicting_labels_are_quarantined() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let base = temp.path();
        fs::create_dir_all(base.join("audio/00"))?;
        let mut meta = fs::File::create(base.join("metadata.jsonl"))?;
        for (n, data, ipa, audio_tags, ipa_tags) in [
            (1, "same", "bʊk", "US", "US"),
            (2, "same", "bʊk", "US", "US"),
            (3, "conflict", "bʊk", "US", "US"),
            (3, "conflict", "buːk", "US", "US"),
            (4, "wrong accent", "bʊk", "UK", "US"),
            (5, "unselected", "bʊk", "Australia", "Australia"),
        ] {
            let id = format!("{n:032x}");
            let path = format!("audio/00/{id}.mp3");
            fs::write(base.join(&path), data)?;
            writeln!(
                meta,
                "{}",
                serde_json::json!({
                    "file_name":path,"audio_id":id,"word":"book","ipa":ipa,
                    "lang_code":"en","audio_tags":[audio_tags],"ipa_tags":[ipa_tags],
                    "audio_url":"url","source_page":"source"
                })
            )?;
        }
        drop(meta);
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("../src/audio.sql"))?;
        db.execute("INSERT INTO words VALUES('id','book')", [])?;
        recordings(&db, base, &HashMap::from([("book".into(), "id".into())]))?;
        let counts: (i64, i64, i64, i64) = db.query_row(
            "SELECT (SELECT count(*) FROM files), count(*), sum(ambiguous),
             (SELECT count(*) FROM recordings) FROM audio",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        assert_eq!(counts, (5, 4, 1, 1));
        Ok(())
    }
}
