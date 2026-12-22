use rusqlite::{params, Connection, OpenFlags};
use std::fs::OpenOptions;
use std::path::Path;

pub struct Library(Connection);
impl Library {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS records(id TEXT PRIMARY KEY, data TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS meta(id INTEGER PRIMARY KEY CHECK(id=1), rev INTEGER NOT NULL);
            INSERT OR IGNORE INTO meta VALUES(1,0);")?;
        Ok(Self(db))
    }

    pub fn open_existing(path: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let library = Self(db);
        library.read()?;
        library.0.execute_batch("PRAGMA journal_mode=WAL;")?;
        Ok(library)
    }

    // SQLite creates a consistent snapshot including changes in the WAL.
    pub fn copy_to(&self, path: &Path) -> Result<Self, String> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(err)?;
        let result = self
            .0
            .execute("VACUUM INTO ?1", [path.to_str().ok_or("无效的数据路径")?])
            .map_err(err)
            .and_then(|_| Self::open_existing(path).map_err(err));
        if result.is_err() {
            // Only remove the destination file created by this operation.
            let _ = std::fs::remove_file(path);
        }
        result
    }

    pub fn read(&self) -> rusqlite::Result<(i64, Vec<(String, String)>)> {
        let tx = self.0.unchecked_transaction()?;
        let revision = tx.query_row("SELECT rev FROM meta WHERE id=1", [], |row| row.get(0))?;
        let rows = tx
            .prepare("SELECT id,data FROM records")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        tx.commit()?;
        Ok((revision, rows))
    }

    pub fn commit(&mut self, revision: i64, batch: Vec<(String, String)>) -> Result<i64, String> {
        let tx = self.0.transaction().map_err(err)?;
        if tx
            .execute(
                "UPDATE meta SET rev=rev+1 WHERE id=1 AND rev=?1",
                [revision],
            )
            .map_err(err)?
            == 0
        {
            return Err("数据已在其他窗口更新，请重新打开单词簿。".into());
        }
        {
            let mut put = tx
                .prepare("INSERT OR REPLACE INTO records(id,data) VALUES(?1,?2)")
                .map_err(err)?;
            for (key, json) in batch {
                put.execute(params![key, json]).map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        Ok(revision + 1)
    }
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_write_is_rejected() {
        let mut db = Library::open(Path::new(":memory:")).unwrap();
        assert_eq!(db.commit(0, vec![("book".into(), "A".into())]), Ok(1));
        assert!(db.commit(0, vec![("book".into(), "B".into())]).is_err());
        assert_eq!(db.read().unwrap(), (1, vec![("book".into(), "A".into())]));
    }
}
