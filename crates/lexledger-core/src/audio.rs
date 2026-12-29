//! Read-only pronunciation index shared by native clients. Audio stays outside the user DB.
use crate::{importers::key_of, lexicon::lookup_key, model::stable_id};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::{collections::HashMap, io::Read, sync::OnceLock};
use unicode_normalization::UnicodeNormalization;

// Only rows from the offline "matches" view are included in this release asset.
// The large SQLite index, unverified candidates and user data stay off-device.
#[derive(Clone)]
pub(crate) struct RemoteClip {
    pub id: String,
    pub path: String,
    pub hash: String,
    pub size: usize,
}

struct PackedReading {
    accent: String,
    ordinal: u32,
    key: String,
    clip: RemoteClip,
}

fn packed_index() -> Option<HashMap<String, Vec<PackedReading>>> {
    let mut tsv = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("../../../lexicons/pronunciation.tsv.gz")[..])
        .read_to_string(&mut tsv)
        .ok()?;
    let mut index = HashMap::<String, Vec<PackedReading>>::new();
    for line in tsv.lines() {
        let mut fields = line.split('\t');
        let id = fields.next()?;
        let reading = PackedReading {
            accent: fields.next()?.to_owned(),
            ordinal: fields.next()?.parse().ok()?,
            key: fields.next()?.to_owned(),
            clip: RemoteClip {
                id: fields.next()?.to_owned(),
                path: fields.next()?.to_owned(),
                hash: fields.next()?.to_owned(),
                size: fields.next()?.parse().ok()?,
            },
        };
        index.entry(id.to_owned()).or_default().push(reading);
    }
    Some(index)
}

pub(crate) fn indexed_clip(
    lexicon: &crate::lexicon::Lexicon,
    word: &crate::model::Word,
    accent: &str,
) -> Option<RemoteClip> {
    static INDEX: OnceLock<Option<HashMap<String, Vec<PackedReading>>>> = OnceLock::new();
    let index = INDEX.get_or_init(packed_index).as_ref()?;
    let spelling = lookup_key(&word.key);
    let mut id = stable_id("global-word", &spelling);
    if !index.contains_key(&id) {
        let lower = spelling.to_lowercase();
        if spelling == lower || lexicon.contains_exact(&spelling).ok()? {
            return None;
        }
        id = stable_id("global-word", &lower);
    }
    let readings = index.get(&id)?;
    let input = match accent {
        "uk" => &word.entry.uk,
        "us" => &word.entry.us,
        _ => return None,
    };
    let explicit = [input, &word.entry.phonetic]
        .into_iter()
        .filter_map(|v| v.as_deref())
        .find(|ipa| !ipa.trim().is_empty())
        .map(ipa_key);
    readings
        .iter()
        .find(|r| {
            r.accent == accent
                && match &explicit {
                    Some(key) => r.key == *key,
                    None => r.ordinal == 1,
                }
        })
        .map(|r| r.clip.clone())
}

pub struct AudioIndex(Connection);

#[derive(Debug, PartialEq, Eq)]
pub struct Clip {
    pub word_uuid: String,
    pub audio_uuid: String,
    pub path: String,
    pub sha256: String,
}

/// Only spelling conventions, never remove stress, vowel length or phonemes.
pub fn ipa_key(ipa: &str) -> String {
    ipa.trim_matches(|c: char| c.is_whitespace() || "/[]".contains(c))
        .nfc()
        .filter_map(|c| match c {
            'ɡ' => Some('g'),
            'ɹ' => Some('r'),
            '.' | '\u{0361}' | '\u{035c}' => None,
            _ => Some(c),
        })
        .collect()
}

impl AudioIndex {
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")
            .map_err(|e| e.to_string())?;
        for (key, expected) in [("application_id", 0x4c4c4155), ("user_version", 1)] {
            let actual: i32 = db
                .pragma_query_value(None, key, |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if actual != expected {
                return Err("发音索引格式或版本不匹配".into());
            }
        }
        Ok(Self(db))
    }

    /// Use the global word UUID directly when the caller already has the lexicon key.
    /// Only a missing transcription permits the first bundled pronunciation.
    pub fn by_id(
        &self,
        id: &str,
        accent: &str,
        book_ipa: Option<&str>,
    ) -> rusqlite::Result<Option<Clip>> {
        let explicit = book_ipa.filter(|s| !s.trim().is_empty()).map(ipa_key);
        self.0
            .query_row(
                "SELECT c.word_uuid,a.audio_uuid,c.path,a.sha256
             FROM recordings c JOIN audio a USING(audio_uuid)
             WHERE c.word_uuid=?1 AND c.accent=?2 AND a.ambiguous=0
             AND c.ipa_key=coalesce(?3, (SELECT ipa_key FROM readings
                 WHERE word_uuid=?1 AND accent=?2 AND ordinal=1))
             ORDER BY c.audio_uuid LIMIT 1",
                params![id, accent, explicit],
                |r| {
                    Ok(Clip {
                        word_uuid: r.get(0)?,
                        audio_uuid: r.get(1)?,
                        path: r.get(2)?,
                        sha256: r.get(3)?,
                    })
                },
            )
            .optional()
    }

    /// Resolve aliases as in the built-in lexicon. Do not fall through to another
    /// spelling just because the exact headword has no matching recording.
    pub fn lookup(
        &self,
        word: &str,
        accent: &str,
        book_ipa: Option<&str>,
    ) -> rusqlite::Result<Option<Clip>> {
        let key = lookup_key(&key_of(word));
        let id = stable_id("global-word", &key);
        let lower = key.to_lowercase();
        if key != lower
            && !self.0.query_row(
                "SELECT EXISTS(SELECT 1 FROM words WHERE word_uuid=?1)",
                [&id],
                |r| r.get::<_, bool>(0),
            )?
        {
            return self.by_id(&stable_id("global-word", &lower), accent, book_ipa);
        }
        self.by_id(&id, accent, book_ipa)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_ipa_or_first_reading_only() -> rusqlite::Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("audio.sql"))?;
        let id = stable_id("global-word", "read");
        db.execute("INSERT INTO words VALUES(?1,'read')", [&id])?;
        db.execute(
            "INSERT INTO words VALUES(?1,'READ')",
            [stable_id("global-word", "READ")],
        )?;
        db.execute_batch(
            "INSERT INTO audio VALUES('one','sha1',1,0),('two','sha2',1,0);
            INSERT INTO files VALUES('a.mp3','one','a'),('b.mp3','two','b');",
        )?;
        db.execute("INSERT INTO readings VALUES(?1,'uk',1,'riːd','riːd','edit'),(?1,'uk',2,'red','red','edit'),(?1,'us',1,'riːd','riːd','edit')",[&id])?;
        db.execute(
            "INSERT INTO recordings VALUES
            (?1,'uk','riːd','one','a.mp3','a'),
            (?1,'uk','red','two','b.mp3','b'),
            (?1,'us','red','two','b.mp3','b')",
            [&id],
        )?;
        let index = AudioIndex(db);
        assert_eq!(index.lookup("Read", "uk", None)?.unwrap().audio_uuid, "one");
        assert_eq!(
            index.by_id(&id, "uk", Some("/ɹ.ed/"))?.unwrap().audio_uuid,
            "two"
        );
        assert!(index.lookup("READ", "uk", None)?.is_none());
        assert!(index.by_id(&id, "us", None)?.is_none());
        assert!(index.by_id(&id, "uk", Some("rid"))?.is_none());
        assert!(index.by_id(&id, "uk", Some("[]"))?.is_none());
        assert!(index.by_id(&id, "au", None)?.is_none());
        Ok(())
    }
}
