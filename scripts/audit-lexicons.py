"""Read-only offline audit of LexLedger pronunciation tables."""
import argparse
import csv
import gzip
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCES = {"edit", "cmu", "mfa", "alias", "rule"}


def valid_ipa(value):
    return not value or all(part and not any((c.isspace() and c!=" ") or c in "/[]\\" for c in part)
                            for part in value.split("|"))


def audit(path, header, stats):
    rows = {}
    with gzip.open(path, "rt", encoding="utf-8", newline="") as stream:
        reader = csv.reader(stream, delimiter="\t", quoting=csv.QUOTE_NONE)
        if next(reader, None) != header:
            raise ValueError(f"{path.name}: unexpected header")
        for line, fields in enumerate(reader, 2):
            stats["rows"] += 1
            if len(fields) != len(header):
                stats["bad columns"] += 1
                continue
            row = dict(zip(header, fields))
            key = fields[0]
            if not key or key != key.strip():
                stats["invalid key"] += 1
                continue
            if key in rows:
                stats["duplicate keys"] += 1
                continue
            rows[key] = row
            for name, value in row.items():
                if not value:
                    stats[f"empty {name}"] += 1
                elif value != value.strip() or not value.strip():
                    stats[f"edge whitespace {name}"] += 1
                if name in ("us", "uk") and not valid_ipa(value):
                    stats[f"invalid {name} IPA"] += 1
                if name.endswith("_source") and value not in SOURCES:
                    stats["invalid source"] += 1
            if row.get("us") and row.get("uk"):
                stats["both accents"] += 1
    return rows


def classify(word, phon, wiki):
    p, w = phon.get(word, {}), wiki.get(word, {})
    result = []
    for accent in ("us", "uk"):
        source = p.get(accent + "_source", "")
        if p.get(accent) and source == "edit":
            result.append("edit")
        elif w.get(accent):
            result.append("wiktionary")
        elif p.get(accent) and source in {"cmu", "mfa", "alias"}:
            result.append(source)
        elif p.get(accent) and source == "rule":
            result.append("rule")
        else:
            result.append("missing")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("book", nargs="?", type=Path, help="optional UTF-8 TSV with word or 单词 header")
    args = parser.parse_args()
    ps, ws = Counter(), Counter()
    phon = audit(ROOT / "lexicons/phonetics.tsv.gz",
                 ["key", "us", "uk", "us_source", "uk_source"], ps)
    wiki = audit(ROOT / "lexicons/wiktionary.tsv.gz", ["title", "us", "uk", "zh"], ws)
    for name, rows, stats in (("phonetics", phon, ps), ("wiktionary", wiki, ws)):
        print(name, "unique keys:", len(rows), dict(stats))
    keys = phon.keys() | wiki.keys()

    def report(words):
        counts = Counter()
        for word in words:
            us, uk = classify(word, phon, wiki)
            counts["entries"] += 1
            for accent, source in (("us", us), ("uk", uk)):
                counts[f"{accent} {source}"] += 1
            if us != "missing" and uk != "missing":
                counts["both available"] += 1
                if "rule" not in (us, uk):
                    counts["both non-rule"] += 1
            if wiki.get(word, {}).get("zh"):
                counts["zh available"] += 1
        print(dict(counts))

    print("Combined exact-key coverage")
    report(keys)
    if args.book:
        sources = {"phonetics": phon, "wiktionary": wiki}
        matched = []
        hits = Counter()
        with args.book.open(encoding="utf-8-sig", newline="") as stream:
            reader = csv.reader(stream, delimiter="\t", quoting=csv.QUOTE_NONE)
            header = [field.strip() for field in next(reader, [])]
            column = next((name for name in ("单词", "word") if name in header), None)
            if column is None:
                raise ValueError("word or 单词 header missing")
            index = header.index(column)
            for row in reader:
                if len(row) <= index or not row[index].strip():
                    hits["empty word"] += 1
                    continue
                word = re.sub(r'\s*[（(](?:美|英)(?:式)?\s+[A-Za-z-]+[)）]$', '', row[index].strip().replace('’',"'").replace('‘',"'"))
                hits["words"] += 1
                for name, table in sources.items():
                    if word in table:
                        hits[name + " exact"] += 1
                    elif word.lower() in table:
                        hits[name + " lowercase"] += 1
                    else:
                        hits[name + " miss"] += 1
                if word in keys:
                    hits["exact"] += 1
                elif word.lower() in keys:
                    hits["lowercase"] += 1
                    word = word.lower()
                else:
                    hits["miss"] += 1
                    continue
                matched.append(word)
        print("Book matches", dict(hits))
        report(matched)


if __name__ == "__main__":
    main()
