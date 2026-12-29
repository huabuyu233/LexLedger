"""Export ONLY strict built-in matches. No recordings, URLs, or credentials."""
from pathlib import Path
import gzip
import re
import sqlite3

root = Path(__file__).resolve().parents[1]
source = root / "单词发音/发音索引.sqlite"
db = sqlite3.connect(source.as_uri() + "?mode=ro", uri=True)
rows = db.execute("""
  SELECT word_uuid, accent, ordinal, ipa_key, audio_uuid, path, sha256, bytes
  FROM matches JOIN audio USING(audio_uuid) WHERE NOT ambiguous
  ORDER BY word_uuid, accent, ordinal, audio_uuid, path
""")
lines = []
seen = set()
for word, accent, ordinal, ipa, uid, path, sha, size in rows:
    if not re.fullmatch(r"audio/([a-f0-9]{2})/\1[a-f0-9]{30}\.mp3", path):
        raise ValueError("Unsafe audio path")
    if not re.fullmatch(r"[0-9a-f]{64}", sha) or not 0 < size <= 1024 * 1024:
        raise ValueError("Invalid audio metadata")
    if (word, accent, ordinal) in seen:
        continue
    seen.add((word, accent, ordinal))
    lines.append("\t".join(map(str, (word, accent, ordinal, ipa, uid, path, sha, size))))
if not lines:
    raise ValueError("Empty index")
(root / "lexicons/pronunciation.tsv.gz").write_bytes(
    gzip.compress(("\n".join(lines) + "\n").encode("utf8"), mtime=0)
)
print(len(lines), "readings")
