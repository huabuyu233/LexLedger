use super::*;

impl Core {
    /// Browse uncut words in book order without changing study progress.
    pub(super) fn quick_browse(&mut self, book_id: &str, action: &str) -> Result<Value> {
        if !matches!(action, "resume" | "next" | "previous" | "peek" | "restart") {
            return Err(error("invalid_request", "速刷操作无效"));
        }

        let book = self.book(book_id)?;
        let available: Vec<usize> = book
            .words
            .iter()
            .enumerate()
            .filter_map(|(i, word)| {
                let cut = self.data.personal.get(&word.key).is_some_and(|p| p.cut);
                (!cut).then_some(i)
            })
            .collect();
        let saved = self.data.prefs.quick_positions.get(book_id);
        let saved_index = saved.and_then(|id| book.words.iter().position(|w| &w.id == id));
        let saved_position = saved_index.and_then(|i| available.iter().position(|&v| v == i));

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

        Ok(json!({
            "bookId":book_id, "current":current, "previous":previous, "next":next,
            "details":details, "index":position, "total":total,
            "canPrevious":previous.is_some(), "canNext":next.is_some()
        }))
    }
}
