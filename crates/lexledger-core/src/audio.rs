//! Read-only pronunciation index shared by native clients. Audio stays outside the user DB.
use crate::{importers::key_of, lexicon::lookup_key, model::stable_id};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::{collections::HashMap, io::Read, sync::OnceLock};

pub(crate) const ORIGINALS: &str = "wiktionary-ipa-audio-en";
pub(crate) const US_B: &str = "us-b-v1";
// Sorted UUID (16), SHA-256 (32), little-endian byte length (4).
// Query directly in the binary rather than expanding 185k strings on Android.
const SUPPLEMENT: &[[u8; 52]] = include_bytes!("../../../lexicons/us-b-v1.bin")
    .as_chunks::<52>()
    .0;

#[derive(Clone)]
pub(crate) struct RemoteClip {
    pub id: String,
    pub path: String,
    pub hash: String,
    pub size: usize,
}

#[derive(Default)]
struct Clips {
    us: Option<RemoteClip>,
    uk: Option<RemoteClip>,
}

fn packed_index() -> Option<HashMap<String, Clips>> {
    let mut tsv = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("../../../lexicons/pronunciation.tsv.gz")[..])
        .read_to_string(&mut tsv)
        .ok()?;
    let mut index = HashMap::<String, Clips>::new();
    for line in tsv.lines() {
        let mut fields = line.split('\t');
        let pair = index.entry(fields.next()?.to_owned()).or_default();
        let slot = match fields.next()? {
            "us" => &mut pair.us,
            "uk" => &mut pair.uk,
            _ => return None,
        };
        let clip = RemoteClip {
            id: fields.next()?.to_owned(),
            path: format!("{ORIGINALS}/{}", fields.next()?),
            hash: fields.next()?.to_owned(),
            size: fields.next()?.parse().ok()?,
        };
        if fields.next().is_some() || slot.replace(clip).is_some() {
            return None;
        }
    }
    Some(index)
}

fn generated(id: &str) -> Option<RemoteClip> {
    let key = uuid::Uuid::parse_str(id).ok()?;
    let pos = SUPPLEMENT
        .binary_search_by(|row| row[..16].cmp(key.as_bytes()))
        .ok()?;
    let row = &SUPPLEMENT[pos];
    let hash: String = row[16..48].iter().map(|b| format!("{b:02x}")).collect();
    let name = key.simple().to_string();
    Some(RemoteClip {
        id: stable_id("audio-sha256", &hash),
        path: format!("{US_B}/audio/{}/{name}.mp3", &name[..2]),
        hash,
        size: u32::from_le_bytes(row[48..].try_into().ok()?) as usize,
    })
}

pub(crate) fn indexed_clip(
    lexicon: &crate::lexicon::Lexicon,
    word: &crate::model::Word,
    accent: &str,
) -> Option<RemoteClip> {
    static INDEX: OnceLock<Option<HashMap<String, Clips>>> = OnceLock::new();
    let index = INDEX.get_or_init(packed_index).as_ref()?;
    let spelling = lookup_key(&word.key);
    let lookup = |key: &str| {
        let id = stable_id("global-word", key);
        match accent {
            "us" => index
                .get(&id)
                .and_then(|pair| pair.us.clone())
                .or_else(|| generated(&id)),
            "uk" => index.get(&id)?.uk.clone(),
            _ => None,
        }
    };
    let clip = lookup(&spelling);
    if clip.is_some() {
        return clip;
    }
    let lower = spelling.to_lowercase();
    if spelling == lower || lexicon.contains_exact(&spelling).ok()? {
        return None;
    }
    lookup(&lower)
}

pub struct AudioIndex(Connection);

#[derive(Debug, PartialEq, Eq)]
pub struct Clip {
    pub word_uuid: String,
    pub audio_uuid: String,
    pub path: String,
    pub sha256: String,
}

impl AudioIndex {
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
        db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")
            .map_err(|e| e.to_string())?;
        for (key, expected) in [("application_id", 0x4c4c4155), ("user_version", 2)] {
            let actual: i32 = db
                .pragma_query_value(None, key, |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if actual != expected {
                return Err("发音索引格式或版本不匹配".into());
            }
        }
        Ok(Self(db))
    }

    pub fn by_id(&self, id: &str, accent: &str) -> rusqlite::Result<Option<Clip>> {
        self.0
            .query_row(
                "SELECT c.word_uuid,a.audio_uuid,c.path,a.sha256
                 FROM recordings c JOIN audio a USING(audio_uuid)
                 WHERE c.word_uuid=?1 AND c.accent=?2",
                params![id, accent],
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
    pub fn lookup(&self, word: &str, accent: &str) -> rusqlite::Result<Option<Clip>> {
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
            return self.by_id(&stable_id("global-word", &lower), accent);
        }
        self.by_id(&id, accent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplement_is_sorted_and_only_fills_missing_us_clips() {
        let original = packed_index().unwrap();
        assert_eq!(
            include_bytes!("../../../lexicons/us-b-v1.bin").len(),
            185761 * 52
        );
        assert!(SUPPLEMENT.windows(2).all(|w| w[0][..16] < w[1][..16]));
        for row in SUPPLEMENT {
            let id = uuid::Uuid::from_slice(&row[..16]).unwrap().to_string();
            assert!(original.get(&id).and_then(|p| p.us.as_ref()).is_none());
            assert!((1..=1048576).contains(&u32::from_le_bytes(row[48..].try_into().unwrap())));
        }
        assert_eq!(original.values().filter(|p| p.us.is_some()).count(), 13092);
        assert_eq!(original.values().filter(|p| p.uk.is_some()).count(), 9855);
    }

    #[test]
    fn word_and_accent_only() -> rusqlite::Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(include_str!("audio.sql"))?;
        let id = stable_id("global-word", "read");
        db.execute("INSERT INTO words VALUES(?1,'read')", [&id])?;
        db.execute(
            "INSERT INTO words VALUES(?1,'READ')",
            [stable_id("global-word", "READ")],
        )?;
        db.execute_batch(
            "INSERT INTO audio VALUES('one','sha1',1),('two','sha2',1);
            INSERT INTO files VALUES('a.mp3','one','a'),('b.mp3','two','b');",
        )?;
        db.execute(
            "INSERT INTO recordings VALUES(?1,'uk','one','a.mp3','a',0)",
            [&id],
        )?;
        assert!(db
            .execute(
                "INSERT INTO recordings VALUES(?1,'uk','two','b.mp3','b',0)",
                [&id]
            )
            .is_err());
        let index = AudioIndex(db);
        assert_eq!(index.lookup("Read", "uk")?.unwrap().audio_uuid, "one");
        assert!(index.lookup("READ", "uk")?.is_none());
        assert!(index.by_id(&id, "us")?.is_none());
        assert!(index.by_id(&id, "au")?.is_none());
        Ok(())
    }
}
