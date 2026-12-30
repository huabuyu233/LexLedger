"""Export the bundled word/accent index and local coverage reports. No MP3s."""
import csv
import gzip
import os
import re
import sqlite3
import struct
import tempfile
import uuid
from pathlib import Path

root = Path(__file__).resolve().parents[1]
source = root / "单词发音/发音索引.sqlite"
report = source.parent / "索引报告"
target = root / "lexicons/pronunciation.tsv.gz"
generated = source.parent / "us-b-v1/index.sqlite"
supplement = target.with_name("us-b-v1.bin")


def export_supplement(words, selected):
    # Each entry is addressable directly in the executable, without a second hash map.
    missing = {key: word for word, key in words if (key, "us") not in selected}
    data = bytearray()
    with sqlite3.connect(generated.as_uri() + "?mode=ro&immutable=1", uri=True) as db:
        if db.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
            raise ValueError("Invalid us-b-v1 database")
        for key, word, accent, uid, path, sha, size in db.execute("""
            SELECT word_uuid,word,accent,audio_uuid,path,sha256,bytes
            FROM clips ORDER BY word_uuid
        """):
            wid = uuid.UUID(key)
            if (accent != "us" or str(wid) != key or missing.pop(key, None) != word
                    or path != f"audio/{wid.hex[:2]}/{wid.hex}.mp3"
                    or not re.fullmatch(r"[0-9a-f]{64}", sha)
                    or not 0 < size <= 1024 * 1024
                    or str(uuid.uuid5(uuid.NAMESPACE_URL, "lexledger/audio-sha256/" + sha)) != uid):
                raise ValueError(f"Invalid or overlapping us-b-v1 clip: {key}")
            data.extend(struct.pack("<16s32sI", wid.bytes, bytes.fromhex(sha), size))
            selected[key, "us"] = (uid, "us-b-v1/" + path)
    if missing:
        raise ValueError(f"Missing {len(missing)} US clips")
    return data


def write_csv(name, header, rows):
    with (report / name).open("w", encoding="utf-8-sig", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(header)
        writer.writerows(rows)


def export(db):
    if db.execute("PRAGMA user_version").fetchone() != (2,):
        raise ValueError("Rebuild the word/accent database with index_audio first")
    # Keep spellings out of filenames. IDs and paths below come from the offline builder.
    rows = db.execute("""
        SELECT word_uuid, accent, audio_uuid, path, sha256, bytes
        FROM recordings JOIN audio USING(audio_uuid)
        ORDER BY word_uuid, accent
    """)
    selected = {}
    lines = []
    for word, accent, uid, path, sha, size in rows:
        if not re.fullmatch(r"audio/([a-f0-9]{2})/\1[a-f0-9]{30}\.mp3", path):
            raise ValueError("Unsafe audio path")
        if not re.fullmatch(r"[0-9a-f]{64}", sha) or not 0 < size <= 1024 * 1024:
            raise ValueError("Invalid audio metadata")
        if accent not in ("us", "uk") or (word, accent) in selected:
            raise ValueError("Invalid or duplicate word/accent pair")
        selected[word, accent] = (uid, "wiktionary-ipa-audio-en/" + path)
        lines.append(f"{word}\t{accent}\t{uid}\t{path}\t{sha}\t{size}\n")
    if not lines:
        raise ValueError("Empty index")
    packed = gzip.compress("".join(lines).encode("utf-8"), mtime=0)
    words = list(db.execute("SELECT word,word_uuid FROM words ORDER BY word"))
    data = export_supplement(words, selected)
    with tempfile.TemporaryDirectory(dir=target.parent) as tmp:
        output = Path(tmp) / target.name
        output.write_bytes(packed)
        binary = Path(tmp) / supplement.name
        binary.write_bytes(data)
        os.replace(binary, supplement)
        os.replace(output, target)

    report.mkdir(exist_ok=True)
    write_csv("录音匹配明细.csv", ["单词", "口音", "单词UUID", "音频UUID", "文件相对路径"],
              ((word, accent, key, *selected[key, accent]) for word, key in words
               for accent in ("us", "uk") if (key, accent) in selected))
    for accent, label in (("us", "美式"), ("uk", "英式")):
        missing = [(word, accent, key) for word, key in words if (key, accent) not in selected]
        write_csv(f"{label}缺口.csv", ["单词", "口音", "单词UUID"], missing)
        print(accent, "matched", len(words) - len(missing), "missing", len(missing))
    print("headwords", len(words), "matched", len({key for key, _ in selected}), "pairs", len(selected))


if __name__ == "__main__":
    db = sqlite3.connect(source.as_uri() + "?mode=ro", uri=True)
    try:
        export(db)
    finally:
        db.close()
