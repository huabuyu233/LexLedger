-- Separate read-only asset. No learning records, local paths or server credentials.
PRAGMA application_id=0x4c4c4155;
PRAGMA user_version=2;
CREATE TABLE words(
    word_uuid TEXT PRIMARY KEY, word TEXT UNIQUE NOT NULL
) WITHOUT ROWID;
CREATE TABLE audio(
    audio_uuid TEXT PRIMARY KEY, sha256 TEXT UNIQUE NOT NULL,
    bytes INTEGER NOT NULL CHECK(bytes>0)
) WITHOUT ROWID;
-- Multiple files can contain exactly the same recording.
CREATE TABLE files(
    path TEXT PRIMARY KEY, audio_uuid TEXT NOT NULL REFERENCES audio, audio_url TEXT NOT NULL,
    UNIQUE(audio_uuid,path)
) WITHOUT ROWID;
-- Exactly one selected file per available word and accent, independent of IPA.
CREATE TABLE recordings(
    word_uuid TEXT NOT NULL REFERENCES words, accent TEXT NOT NULL CHECK(accent IN ('us','uk')),
    audio_uuid TEXT NOT NULL REFERENCES audio, path TEXT NOT NULL, source_page TEXT NOT NULL,
    priority INTEGER NOT NULL,
    FOREIGN KEY(audio_uuid,path) REFERENCES files(audio_uuid,path) ON UPDATE CASCADE,
    PRIMARY KEY(word_uuid,accent)
) WITHOUT ROWID;
