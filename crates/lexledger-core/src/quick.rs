use super::*;

// Only the last book is cached. Any other persisted change (including a cut,
// reset or incoming sync) advances the revision and forces a fresh lookup.
pub(super) struct QuickIndex {
    book_id: String,
    revision: i64,
    available: Vec<usize>,
    position: Option<usize>,
}

impl QuickIndex {
    pub(super) fn upcoming(&self, book: &str, revision: i64, current: usize) -> &[usize] {
        if self.book_id == book && self.revision == revision {
            if let Some(p) = self
                .position
                .filter(|&p| self.available.get(p) == Some(&current))
            {
                return &self.available[p + 1..];
            }
        }
        &[]
    }
}

impl Core {
    /// Browse uncut words in book order without changing study progress.
    pub(super) fn quick_browse(&mut self, book_id: &str, action: &str) -> Result<Value> {
        if !matches!(action, "resume" | "next" | "previous" | "peek" | "restart") {
            return Err(error("invalid_request", "速刷操作无效"));
        }

        if !self
            .quick_index
            .as_ref()
            .is_some_and(|index| index.book_id == book_id && index.revision == self.data.revision)
        {
            let book = self.book(book_id)?;
            let available = book
                .words
                .iter()
                .enumerate()
                .filter_map(|(i, word)| {
                    let cut = self.data.personal.get(&word.key).is_some_and(|p| p.cut);
                    (!cut).then_some(i)
                })
                .collect();
            self.quick_index = Some(QuickIndex {
                book_id: book_id.to_owned(),
                revision: self.data.revision,
                available,
                position: None,
            });
        }
        let book = self.book(book_id)?;
        let index = self.quick_index.as_ref().unwrap();
        let available = &index.available;
        let saved = self.data.prefs.quick_positions.get(book_id);
        let saved_index = index
            .position
            .map(|p| available[p])
            .or_else(|| saved.and_then(|id| book.words.iter().position(|w| &w.id == id)));
        let saved_position = index
            .position
            .or_else(|| saved_index.and_then(|i| available.binary_search(&i).ok()));

        // If the saved word was cut elsewhere, resume at the next available
        // word, falling back to the previous one at the end of the book.
        let position = if available.is_empty() {
            None
        } else if action == "restart" {
            Some(0)
        } else if let Some(p) = saved_position {
            Some(match action {
                "next" => (p + 1).min(available.len() - 1),
                "previous" => p.saturating_sub(1),
                _ => p,
            })
        } else if let Some(i) = saved_index {
            if action == "previous" {
                Some(available.iter().rposition(|&v| v < i).unwrap_or(0))
            } else {
                Some(
                    available
                        .iter()
                        .position(|&v| v > i)
                        .unwrap_or(available.len() - 1),
                )
            }
        } else {
            Some(0)
        };

        let brief = |p: usize| {
            let i = available[p];
            let word = &book.words[i];
            json!({"wordId":word.id,"word":word.entry.word,"number":i + 1})
        };
        let current = position.map(brief);
        let previous = position.and_then(|p| p.checked_sub(1)).map(brief);
        let next = position
            .filter(|&p| p + 1 < available.len())
            .map(|p| brief(p + 1));
        let details = if action == "peek" {
            position
                .map(|p| self.view(book, available[p]))
                .transpose()?
        } else {
            None
        };
        let selected_id = position.map(|p| book.words[available[p]].id.clone());
        let total = available.len();
        if saved != selected_id.as_ref() {
            let mut prefs = self.data.prefs.clone();
            if let Some(id) = selected_id {
                prefs.quick_positions.insert(book_id.to_owned(), id);
            } else {
                prefs.quick_positions.remove(book_id);
            }
            self.persist(
                WriteBatch {
                    prefs: Some(prefs),
                    ..Default::default()
                },
                now(),
            )?;
        }

        // Only advance the cached cursor after the SQLite write succeeds.
        let index = self.quick_index.as_mut().unwrap();
        index.revision = self.data.revision;
        index.position = position;
        Ok(json!({
            "bookId":book_id, "current":current, "previous":previous, "next":next,
            "details":details, "index":position, "total":total,
            "canPrevious":previous.is_some(), "canNext":next.is_some()
        }))
    }
}
