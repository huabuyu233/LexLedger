//! The only public wordbook interchange format. Source files are never retained.
use crate::model::{Book, Word};
use serde_json::{json, Value};

pub const FORMAT: &str = "lexledger.book";
pub const VERSION: u32 = 1;

pub fn document(book: &Book) -> Value {
    let words: Vec<Value> = book
        .words
        .iter()
        .map(|w| {
            // Whitelist book content. Personal fields and review history never belong here.
            let entry = &w.entry;
            let mut row = json!({"id":w.id,"key":w.key,"word":entry.word,"unit":entry.unit,
            "meaning":entry.meaning,"phonetic":entry.phonetic,"us":entry.us,"uk":entry.uk});
            row.as_object_mut().unwrap().retain(|_, v| !v.is_null());
            row
        })
        .collect();
    json!({"format":FORMAT,"version":VERSION,"id":book.id,"name":book.name,"words":words})
}

pub fn read(value: Value) -> Result<Book, String> {
    if value["format"] != FORMAT || value["version"] != VERSION {
        return Err("不支持此 LexLedger 词书版本，请更新应用".into());
    }
    let book: Book = serde_json::from_value(value).map_err(|_| "词书结构无效")?;
    if book.words.is_empty()
        || book.words.iter().any(|w: &Word| {
            w.entry.word.trim().is_empty() || w.entry.note.is_some() || w.entry.anki.is_some()
        })
    {
        return Err("词书应仅包含词条和章节信息".into());
    }
    Ok(book)
}
