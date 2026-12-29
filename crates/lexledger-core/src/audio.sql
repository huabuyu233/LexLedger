-- Separate read-only asset. No learning records, local paths or server credentials.
PRAGMA application_id=0x4c4c4155;
PRAGMA user_version=1;
CREATE TABLE words(
    word_uuid TEXT PRIMARY KEY, word TEXT UNIQUE NOT NULL
) WITHOUT ROWID;
CREATE TABLE readings(
    word_uuid TEXT NOT NULL REFERENCES words,
    accent TEXT NOT NULL CHECK(accent IN ('us','uk')),
    ordinal INTEGER NOT NULL CHECK(ordinal>0),
    ipa TEXT NOT NULL, ipa_key TEXT NOT NULL, source TEXT NOT NULL,
    PRIMARY KEY(word_uuid,accent,ordinal)
) WITHOUT ROWID;
CREATE TABLE audio(
    audio_uuid TEXT PRIMARY KEY, sha256 TEXT UNIQUE NOT NULL,
    bytes INTEGER NOT NULL CHECK(bytes>0), ambiguous INTEGER NOT NULL CHECK(ambiguous IN (0,1))
) WITHOUT ROWID;
-- Multiple files can contain exactly the same recording.
CREATE TABLE files(
    path TEXT PRIMARY KEY, audio_uuid TEXT NOT NULL REFERENCES audio, audio_url TEXT NOT NULL,
    UNIQUE(audio_uuid,path)
) WITHOUT ROWID;
-- Only usable, unambiguous transcriptions of bundled words. A book may specify
-- an exact IPA even when it differs from the bundled default.
CREATE TABLE recordings(
    word_uuid TEXT NOT NULL REFERENCES words, accent TEXT NOT NULL CHECK(accent IN ('us','uk')),
    ipa_key TEXT NOT NULL CHECK(ipa_key<>''), audio_uuid TEXT NOT NULL REFERENCES audio,
    path TEXT NOT NULL, source_page TEXT NOT NULL,
    FOREIGN KEY(audio_uuid,path) REFERENCES files(audio_uuid,path) ON UPDATE CASCADE,
    PRIMARY KEY(word_uuid,accent,ipa_key,audio_uuid)
) WITHOUT ROWID;
CREATE VIEW matches AS
    SELECT r.word_uuid,r.accent,r.ordinal,r.ipa_key,c.audio_uuid,c.path
    FROM readings r JOIN recordings c USING(word_uuid,accent,ipa_key);
