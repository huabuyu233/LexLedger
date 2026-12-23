//! Import formats and word normalization shared by every platform.
use crate::model::{Entry, Word};
use calamine::{open_workbook_from_rs, Reader, Xlsx};
use rusqlite::{params, Connection, DatabaseName, OptionalExtension};
use scraper::{Html, Node};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io::{Cursor, Read},
    ptr::NonNull,
};
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

const MAX_INPUT: u64 = 256 * 1024 * 1024;
const MAX_ANKI: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImportPreview {
    pub rows: Vec<Entry>,
    pub skipped: usize,
}

fn error(err: impl std::fmt::Display) -> String {
    err.to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Word,
    Meaning,
    Phonetic,
    Us,
    Uk,
    Note,
    Unit,
}

fn name_of(name: &str) -> Option<Field> {
    match name.trim().to_lowercase().as_str() {
        "word" | "term" | "expression" | "front" | "headword" | "单词" | "英文" | "词目"
        | "词汇" | "英语" | "正面" | "短语" => Some(Field::Word),
        "meaning" | "definition" | "translation" | "back" | "释义" | "中文" | "中文释义"
        | "解释" | "背面" | "翻译" => Some(Field::Meaning),
        "us" | "us_ipa" | "ipa_us" | "usipa" | "phonetic_us" | "美式音标" | "美音" | "美标" => {
            Some(Field::Us)
        }
        "uk" | "uk_ipa" | "ipa_uk" | "ukipa" | "phonetic_uk" | "英式音标" | "英音" | "英标" => {
            Some(Field::Uk)
        }
        "phonetic" | "ipa" | "音标" | "phonetics" | "pronunciation" => Some(Field::Phonetic),
        "mnemonic" | "note" | "memo" | "notes" | "助记" | "备注" | "助记备注" | "笔记" => {
            Some(Field::Note)
        }
        "unit" | "chapter" | "list" | "lesson" | "章节" | "单元" | "分组" => {
            Some(Field::Unit)
        }
        _ => None,
    }
}

fn set_field(entry: &mut Entry, field: Field, value: &str) {
    let value = value.trim().to_owned();
    match field {
        Field::Word => entry.word = value,
        Field::Meaning => entry.meaning = Some(value),
        Field::Phonetic => entry.phonetic = Some(value),
        Field::Us => entry.us = Some(value),
        Field::Uk => entry.uk = Some(value),
        Field::Note => entry.note = Some(value),
        Field::Unit => entry.unit = Some(value),
    }
}

fn object_row(value: &Value) -> Entry {
    let mut result = Entry::default();
    if let Some(object) = value.as_object() {
        for (name, value) in object {
            let Some(field) = name_of(name) else { continue };
            match value {
                Value::String(text) => set_field(&mut result, field, text),
                Value::Bool(_) | Value::Number(_) => {
                    set_field(&mut result, field, &value.to_string());
                }
                _ => {}
            }
        }
    }
    result
}

fn row_from_fields(fields: &[Option<Field>], values: &[String]) -> Entry {
    let mut row = Entry::default();
    for (field, value) in fields.iter().zip(values) {
        if let Some(field) = field {
            set_field(&mut row, *field, value);
        }
    }
    row
}

fn grid(rows: Vec<Vec<String>>) -> Vec<Entry> {
    let Some(first) = rows.first() else {
        return Vec::new();
    };
    let header = first.iter().any(|v| name_of(v) == Some(Field::Word))
        && (first.len() > 1 || first[0] == "单词");
    let order = if header {
        first.iter().map(|v| name_of(v)).collect::<Vec<_>>()
    } else if first.len() >= 3 && first[1].trim_start().starts_with(['/', '[']) {
        vec![
            Some(Field::Word),
            Some(Field::Phonetic),
            Some(Field::Meaning),
            Some(Field::Note),
            Some(Field::Unit),
        ]
    } else {
        vec![
            Some(Field::Word),
            Some(Field::Meaning),
            Some(Field::Phonetic),
            Some(Field::Note),
            Some(Field::Unit),
        ]
    };
    rows.into_iter()
        .skip(usize::from(header))
        .map(|values| row_from_fields(&order, &values))
        .filter(|row| !row.word.is_empty())
        .collect()
}

// csv's basic reader is deliberately tolerant of unterminated quoted fields.
// Reject those before parsing so a broken import cannot merge all following entries.
fn check_csv_quotes(source: &str, delimiter: u8) -> Result<(), String> {
    #[derive(Clone, Copy)]
    enum State {
        Start,
        Value,
        Quoted,
        Closed,
    }
    use State::*;
    let mut state = Start;
    for byte in source.bytes() {
        let separator = matches!(byte, b'\r' | b'\n') || byte == delimiter;
        state = match state {
            Start if byte == b'"' => Quoted,
            Start if separator => Start,
            Start => Value,
            Value if separator => Start,
            Value => Value,
            Quoted if byte == b'"' => Closed,
            Quoted => Quoted,
            Closed if byte == b'"' => Quoted,
            Closed if separator => Start,
            Closed if byte.is_ascii_whitespace() => Closed,
            Closed => return Err("CSV 引号不匹配。".into()),
        };
    }
    if matches!(state, Quoted) {
        return Err("CSV 引号不匹配。".into());
    }
    Ok(())
}

/// `ext` is empty for pasted text, otherwise csv/tsv/json/txt (case insensitive).
pub fn parse_text(source: &str, ext: &str) -> Result<Vec<Entry>, String> {
    if source.len() as u64 > MAX_INPUT {
        return Err("请使用小于 256 MB 的文件。".into());
    }
    let text = source.strip_prefix('\u{feff}').unwrap_or(source).trim_end();
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    if ext == "json" || (ext.is_empty() && text.trim_start().starts_with(['[', '{'])) {
        let root: Value = serde_json::from_str(text).map_err(error)?;
        if root["format"] == crate::book_format::FORMAT {
            return Ok(crate::book_format::read(root)?
                .words
                .into_iter()
                .map(|w| w.entry)
                .collect());
        }
        let rows = root
            .as_array()
            .or_else(|| {
                root.get("words")
                    .or_else(|| root.get("entries"))
                    .and_then(Value::as_array)
            })
            .ok_or("JSON 需要词条数组或 words 数组。")?;
        return Ok(rows
            .iter()
            .map(|r| {
                if let Some(word) = r.as_str() {
                    Entry {
                        word: word.trim().into(),
                        ..Entry::default()
                    }
                } else {
                    object_row(r)
                }
            })
            .filter(|r| !r.word.is_empty())
            .collect());
    }
    let tab = text.contains('\t');
    if ext == "csv"
        || ext == "tsv"
        || tab
        || (ext.is_empty() && !text.is_empty() && text.lines().all(|s| s.contains(',')))
    {
        let delimiter = if ext == "tsv" || tab { b'\t' } else { b',' };
        check_csv_quotes(text, delimiter)?;
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(false)
            .flexible(true)
            .from_reader(text.as_bytes());
        let mut rows = Vec::new();
        for record in reader.records() {
            let row = record
                .map_err(error)?
                .iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            if row.iter().any(|value| !value.trim().is_empty()) {
                rows.push(row);
            }
        }
        return Ok(grid(rows));
    }
    let mut unit = String::new();
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(chapter) = line.strip_prefix('#') {
            unit = chapter.trim().into();
        } else if !line.is_empty() {
            rows.push(Entry {
                word: line.into(),
                unit: Some(unit.clone()),
                ..Entry::default()
            });
        }
    }
    Ok(rows)
}

/// Decode the original selected file bytes. No media is written or processed.
pub fn parse_file(name: &str, bytes: &[u8]) -> Result<ImportPreview, String> {
    if bytes.len() as u64 > MAX_INPUT {
        return Err("请使用小于 256 MB 的文件。".into());
    }
    let extension = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if extension == "apkg" {
        return anki(bytes);
    }
    let rows = if extension == "xlsx" {
        xlsx(bytes)?
    } else if matches!(extension.as_str(), "txt" | "csv" | "tsv" | "json") {
        parse_text(&String::from_utf8_lossy(bytes), &extension)?
    } else {
        return Err("支持 TXT、CSV、TSV、JSON、XLSX 或 APKG。".into());
    };
    Ok(ImportPreview { rows, skipped: 0 })
}

fn xlsx(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    // The compressed size alone is not a bound for a spreadsheet.
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(error)?;
    let mut expanded = 0u64;
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(error)?;
        expanded = expanded
            .checked_add(entry.size())
            .ok_or("解压后的工作表过大。")?;
        if expanded > MAX_INPUT {
            return Err("解压后的工作表过大。".into());
        }
    }
    drop(archive);
    let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).map_err(error)?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or("未找到工作表。")?
        .map_err(error)?;
    let rows = range
        .rows()
        .map(|cells| cells.iter().map(ToString::to_string).collect::<Vec<_>>())
        .collect();
    Ok(grid(rows))
}

fn remove_sound_references(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut result = String::new();
    let mut from = 0;
    while let Some(offset) = lower[from..].find("[sound:") {
        let start = from + offset;
        let Some(end_offset) = lower[start..].find(']') else {
            break;
        };
        result.push_str(&text[from..start]);
        from = start + end_offset + 1;
    }
    result.push_str(&text[from..]);
    result
}

fn clean(html: &str) -> String {
    let fragment = Html::parse_fragment(html);
    let blocked = |name: &str| {
        matches!(
            name,
            "script" | "style" | "svg" | "audio" | "video" | "img" | "iframe" | "object"
        )
    };
    let mut text = String::new();
    for node in fragment.tree.root().descendants() {
        if node
            .ancestors()
            .any(|a| matches!(a.value(), Node::Element(element) if blocked(element.name())))
        {
            continue;
        }
        match node.value() {
            Node::Text(value) => text.push_str(&value.text),
            Node::Element(element) if element.name() == "br" => text.push('\n'),
            _ => {}
        }
    }
    remove_sound_references(&text).trim().to_owned()
}

fn read_bounded(reader: impl Read, limit: u64, message: &str) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(error)?;
    if data.len() as u64 > limit {
        return Err(message.into());
    }
    Ok(data)
}

fn anki(bytes: &[u8]) -> Result<ImportPreview, String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(error)?;
    let mut files = [None; 3];
    let mut total = 0u64;
    for i in 0..archive.len() {
        let file = archive.by_index_raw(i).map_err(error)?;
        let slot = match file.name() {
            "collection.anki2" => 0,
            "collection.anki21" => 1,
            "collection.anki21b" => 2,
            _ => continue,
        };
        total = total
            .checked_add(file.size())
            .ok_or("牌组数据超过 128 MB。")?;
        if total > MAX_ANKI {
            return Err("牌组数据超过 128 MB。".into());
        }
        files[slot] = Some(i);
    }
    let (format, index) = files
        .into_iter()
        .enumerate()
        .rev()
        .find_map(|(slot, index)| index.map(|i| (slot, i)))
        .ok_or("未找到 Anki 牌组。")?;
    let raw = read_bounded(
        archive.by_index(index).map_err(error)?,
        MAX_ANKI,
        "牌组数据超过 128 MB。",
    )?;
    drop(archive);
    let raw = if format == 2 {
        let decoder = ruzstd::decoding::StreamingDecoder::new(Cursor::new(raw)).map_err(error)?;
        read_bounded(decoder, MAX_ANKI, "解压后的牌组过大。")?
    } else {
        raw
    };
    let db = readonly_anki_db(&raw)?;
    let models = read_models(&db)?;
    let history = read_history(&db)?;
    let mut query = db
        .prepare("SELECT id,mid,flds FROM notes ORDER BY id")
        .map_err(error)?;
    let mut records = query.query([]).map_err(error)?;
    let mut result = ImportPreview::default();
    while let Some(record) = records.next().map_err(error)? {
        let nid: i64 = record.get(0).map_err(error)?;
        let mid: i64 = record.get(1).map_err(error)?;
        let raw: String = record.get(2).map_err(error)?;
        let parts = raw.split('\u{1f}').map(clean).collect::<Vec<_>>();
        let names = models.get(&mid).map(Vec::as_slice).unwrap_or(&[]);
        let fields = names.iter().map(|n| name_of(n)).collect::<Vec<_>>();
        let mut row = row_from_fields(&fields, &parts);
        let word_index = fields.iter().position(|f| *f == Some(Field::Word));
        if word_index.is_none() {
            row.word = parts.first().cloned().unwrap_or_default();
        }
        if !fields.contains(&Some(Field::Meaning)) && word_index.unwrap_or(0) == 0 {
            row.meaning = parts.get(1).cloned();
        }
        if row.word.is_empty() || row.word.contains("{{c") {
            result.skipped += 1;
        } else {
            row.anki = history.get(&nid).cloned();
            result.rows.push(row);
        }
    }
    Ok(result)
}

fn readonly_anki_db(raw: &[u8]) -> Result<Connection, String> {
    if raw.len() < 100 || !raw.starts_with(b"SQLite format 3\0") {
        return Err("Anki 牌组数据库格式无效。".into());
    }
    let mut db = Connection::open_in_memory().map_err(error)?;
    // rusqlite's deserialize requires SQLite-allocated memory, so ownership passes
    // directly to SQLite at construction. The bounded input stays within usize/i64.
    let ptr =
        NonNull::new(unsafe { rusqlite::ffi::sqlite3_malloc64(raw.len() as u64).cast::<u8>() })
            .ok_or("无法分配牌组数据缓冲区。")?;
    let owned = unsafe {
        std::ptr::copy_nonoverlapping(raw.as_ptr(), ptr.as_ptr(), raw.len());
        rusqlite::serialize::OwnedData::from_raw_nonnull(ptr, raw.len())
    };
    db.deserialize(DatabaseName::Main, owned, true)
        .map_err(error)?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")
        .map_err(error)?;
    Ok(db)
}

fn has_table(db: &Connection, name: &str) -> Result<bool, String> {
    db.query_row(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
        params![name],
        |_| Ok(true),
    )
    .optional()
    .map(|result| result.unwrap_or(false))
    .map_err(error)
}

fn read_models(db: &Connection) -> Result<HashMap<i64, Vec<String>>, String> {
    let mut models = HashMap::<i64, Vec<String>>::new();
    if has_table(db, "fields")? {
        let mut stmt = db
            .prepare("SELECT ntid,ord,name FROM fields NOT INDEXED")
            .map_err(error)?;
        let mut rows = stmt.query([]).map_err(error)?;
        while let Some(row) = rows.next().map_err(error)? {
            let id: i64 = row.get(0).map_err(error)?;
            let ord: i64 = row.get(1).map_err(error)?;
            let name: String = row.get(2).map_err(error)?;
            let ord = usize::try_from(ord).map_err(error)?;
            if ord > 4096 {
                return Err("Anki 字段序号过大。".into());
            }
            let names = models.entry(id).or_default();
            if ord >= names.len() {
                names.resize(ord + 1, String::new());
            }
            names[ord] = name;
        }
    } else {
        let raw: String = db
            .query_row("SELECT models FROM col LIMIT 1", [], |r| r.get(0))
            .optional()
            .map_err(error)?
            .unwrap_or_else(|| "{}".into());
        let value: Value = serde_json::from_str(&raw).map_err(error)?;
        let object = value.as_object().ok_or("Anki 卡片模板格式无效。")?;
        for (id, model) in object {
            let Ok(id) = id.parse::<i64>() else { continue };
            let Some(fields) = model.get("flds").and_then(Value::as_array) else {
                continue;
            };
            models.insert(
                id,
                fields
                    .iter()
                    .map(|f| {
                        f.get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned()
                    })
                    .collect(),
            );
        }
    }
    Ok(models)
}

fn read_history(db: &Connection) -> Result<HashMap<i64, Vec<i64>>, String> {
    let mut history = HashMap::<i64, Vec<i64>>::new();
    if has_table(db, "revlog")? {
        let mut stmt = db.prepare(
            "SELECT cards.nid,revlog.id FROM revlog JOIN cards ON cards.id=revlog.cid ORDER BY revlog.id"
        ).map_err(error)?;
        let mut rows = stmt.query([]).map_err(error)?;
        while let Some(row) = rows.next().map_err(error)? {
            history
                .entry(row.get(0).map_err(error)?)
                .or_default()
                .push(row.get(1).map_err(error)?);
        }
    }
    Ok(history)
}

/// Match the spelling identity of v0.1.1. Keep case-sensitive words distinct.
pub fn key_of(word: &str) -> String {
    word.nfc()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Merge duplicates in first-seen order. Empty chapters are split every 80 unique entries.
pub fn normalize(rows: Vec<Entry>) -> Vec<Word> {
    let mut index = HashMap::<String, usize>::new();
    let mut result = Vec::<Word>::new();
    let mut definitions = Vec::<Vec<String>>::new();
    let mut seen = Vec::<HashSet<String>>::new();
    for mut row in rows {
        let key = key_of(&row.word);
        if key.is_empty() {
            continue;
        }
        let position = if let Some(&position) = index.get(&key) {
            let word = &mut result[position].entry;
            take_if_missing(&mut word.phonetic, row.phonetic.take());
            take_if_missing(&mut word.us, row.us.take());
            take_if_missing(&mut word.uk, row.uk.take());
            take_if_missing(&mut word.note, row.note.take());
            if let Some(records) = row.anki.take() {
                word.anki.get_or_insert_with(Vec::new).extend(records);
            }
            position
        } else {
            let position = result.len();
            let chapter = row.unit.as_deref().unwrap_or("").trim();
            row.unit = Some(if chapter.is_empty() {
                format!("List {}", position / 80 + 1)
            } else {
                chapter.to_owned()
            });
            row.word = key.clone();
            let entry = row.clone();
            index.insert(key.clone(), position);
            result.push(Word {
                entry,
                key,
                id: String::new(),
            });
            definitions.push(Vec::new());
            seen.push(HashSet::new());
            position
        };
        if let Some(meaning) = row
            .meaning
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            if seen[position].insert(meaning.to_owned()) {
                definitions[position].push(meaning.to_owned());
            }
        }
    }
    for (word, meanings) in result.iter_mut().zip(definitions) {
        word.entry.meaning = Some(meanings.join("、"));
    }
    result
}

fn take_if_missing(target: &mut Option<String>, candidate: Option<String>) {
    if target.as_deref().unwrap_or("").is_empty() {
        *target = candidate;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn normalize_matches_v011() {
        let rows = parse_text("# A\ntake   off\nZ\n# B\ntake off", "txt").unwrap();
        let result = normalize(rows);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].key, "take off");
        assert_eq!(result[0].entry.unit.as_deref(), Some("A"));
        let rows = parse_text(
            "word,meaning,unit\nfoo,first,A\nfoo,second,B\nfoo,first,C",
            "csv",
        )
        .unwrap();
        let merged = normalize(rows);
        assert_eq!(merged[0].entry.meaning.as_deref(), Some("first、second"));
        assert_eq!(merged[0].entry.unit.as_deref(), Some("A"));
        let generated = normalize(
            (0..81)
                .map(|i| Entry {
                    word: format!("w{i}"),
                    ..Entry::default()
                })
                .collect(),
        );
        assert_eq!(generated[80].entry.unit.as_deref(), Some("List 2"));
    }

    #[test]
    fn text_tabular_and_json_imports() {
        let csv = parse_file("v.CSV", b"word,meaning\nfoo,\"first,second\"\nbar,example").unwrap();
        assert_eq!(csv.rows[0].meaning.as_deref(), Some("first,second"));
        assert_eq!(csv.rows.len(), 2);
        let tsv = parse_file("v.tsv", "单词\t释义\nfoo\t测试".as_bytes()).unwrap();
        assert_eq!(tsv.rows[0].meaning.as_deref(), Some("测试"));
        let json = parse_file(
            "v.json",
            br#"{"entries":["bank",{"word":"water","definition":"H2O"}]}"#,
        )
        .unwrap();
        assert_eq!(json.rows[0].word, "bank");
        assert_eq!(json.rows[1].meaning.as_deref(), Some("H2O"));
        assert!(parse_text("word,meaning\nfoo,\"bad", "csv").is_err());
        let paste = parse_text("foo,bar\nother,meaning", "").unwrap();
        assert_eq!(paste.len(), 2);
    }

    #[test]
    fn strips_media_without_removing_text_or_br() {
        assert_eq!(
            clean("hello &amp; bye<br>你好<script>x</script>[sound:abc.mp3]<img src=x>"),
            "hello & bye\n你好"
        );
        assert_eq!(
            clean("<span>test</span><style>abc</style><audio>media</audio>"),
            "test"
        );
    }

    #[test]
    fn reads_xlsx_first_sheet() {
        let workbook = br#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
        let rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>excel</t></is></c><c r="B1" t="inlineStr"><is><t>超越</t></is></c></row></sheetData></worksheet>"#;
        let bytes = archive(&[
            ("xl/workbook.xml", workbook),
            ("xl/_rels/workbook.xml.rels", rels),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ]);
        let result = parse_file("words.xlsx", &bytes).unwrap();
        assert_eq!(result.rows.len(), 1);
        assert_eq!(result.rows[0].word, "excel");
        assert_eq!(result.rows[0].meaning.as_deref(), Some("超越"));
    }

    fn deck(modern: bool) -> Vec<u8> {
        let db = Connection::open_in_memory().unwrap();
        if modern {
            db.execute_batch(
                "CREATE TABLE fields(ntid,ord,name);
                INSERT INTO fields VALUES(1,0,'Front'),(1,1,'Back');",
            )
            .unwrap();
        } else {
            db.execute_batch("CREATE TABLE col(models);").unwrap();
            db.execute(
                "INSERT INTO col VALUES(?1)",
                [r#"{"1":{"flds":[{"name":"Front"},{"name":"Back"}]}}"#],
            )
            .unwrap();
        }
        db.execute_batch(
            "CREATE TABLE notes(id,mid,flds);
            CREATE TABLE cards(id,nid); CREATE TABLE revlog(id,cid);
            INSERT INTO cards VALUES(8,1); INSERT INTO revlog VALUES(1700000000000,8);",
        )
        .unwrap();
        db.execute(
            "INSERT INTO notes VALUES(1,1,?1)",
            ["<b>fox</b>[sound:fox.wav]\u{1f}狐狸<img src=x><script>bad()</script>"],
        )
        .unwrap();
        db.execute(
            "INSERT INTO notes VALUES(2,1,?1)",
            ["{{c1::word}}\u{1f}跳过"],
        )
        .unwrap();
        let bytes = db.serialize(DatabaseName::Main).unwrap().to_vec();
        if modern {
            // A standard Zstandard frame comprising raw blocks. This exercises the
            // same APKG decoding path without any encoder or native SDK dependency.
            let mut zstd = vec![0x28, 0xb5, 0x2f, 0xfd, 0xa0];
            zstd.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            let chunks = bytes.chunks(64 * 1024);
            let count = chunks.len();
            for (i, block) in chunks.enumerate() {
                let header = ((block.len() as u32) << 3) | u32::from(i + 1 == count);
                zstd.extend_from_slice(&header.to_le_bytes()[..3]);
                zstd.extend_from_slice(block);
            }
            archive(&[("collection.anki21b", &zstd), ("0", b"ignored media")])
        } else {
            archive(&[("collection.anki2", &bytes), ("0", b"ignored media")])
        }
    }

    #[test]
    fn reads_legacy_and_modern_apkg_history() {
        for modern in [false, true] {
            let result = parse_file("fox.apkg", &deck(modern)).unwrap();
            assert_eq!(result.skipped, 1);
            assert_eq!(result.rows.len(), 1);
            assert_eq!(result.rows[0].word, "fox");
            assert_eq!(result.rows[0].meaning.as_deref(), Some("狐狸"));
            assert_eq!(
                result.rows[0].anki.as_deref(),
                Some(&[1_700_000_000_000i64][..])
            );
        }
    }
}
