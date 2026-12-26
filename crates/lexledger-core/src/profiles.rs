use super::*;
use rusqlite::params;
use std::{fs, path::PathBuf};

#[derive(Clone, Serialize)]
pub(super) struct Profile {
    pub id: Uuid,
    name: String,
}

fn db_error(e: rusqlite::Error) -> ApiError {
    storage(e.to_string())
}
fn identity(db: &rusqlite::Connection) -> Result<Profile> {
    let (id, name): (String, String) = db
        .query_row(
            "SELECT id,name FROM local_profile WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(db_error)?;
    Ok(Profile {
        id: Uuid::parse_str(&id).map_err(|_| storage("用户编号无效".into()))?,
        name,
    })
}

pub(super) fn init(store: &Store, profile: Option<Profile>) -> Result<Profile> {
    let p = profile.unwrap_or_else(|| Profile {
        id: Uuid::new_v4(),
        name: "默认用户".into(),
    });
    let db = &store.db;
    db.execute_batch("CREATE TABLE IF NOT EXISTS local_profile(singleton INTEGER PRIMARY KEY CHECK(singleton=1), id TEXT UNIQUE NOT NULL, name TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS sync_state(target TEXT PRIMARY KEY,state TEXT NOT NULL);").map_err(db_error)?;
    db.execute(
        "INSERT OR IGNORE INTO local_profile VALUES(1,?1,?2)",
        params![p.id.to_string(), p.name],
    )
    .map_err(db_error)?;
    identity(db)
}

impl Core {
    fn profile_dir(&self) -> PathBuf {
        let mut name = self.primary.as_os_str().to_owned();
        name.push(".profiles");
        name.into()
    }
    pub(super) fn list_profiles(&self) -> Result<Value> {
        let mut profiles = vec![self.default_profile.clone()];
        let root = self.profile_dir();
        if root.try_exists().map_err(|e| storage(e.to_string()))? {
            for entry in fs::read_dir(root).map_err(|e| storage(e.to_string()))? {
                let entry = entry.map_err(|e| storage(e.to_string()))?;
                let path = entry.path();
                if !entry
                    .file_type()
                    .map_err(|e| storage(e.to_string()))?
                    .is_file()
                    || path.extension().and_then(|s| s.to_str()) != Some("db")
                {
                    continue;
                }
                let Some(id) = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| Uuid::parse_str(s).ok())
                else {
                    continue;
                };
                let db = rusqlite::Connection::open_with_flags(
                    &path,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )
                .map_err(db_error)?;
                let p = identity(&db)?;
                if p.id != id {
                    return Err(storage("用户库编号不一致".into()));
                }
                profiles.push(p);
            }
        }
        profiles[1..].sort_by_key(|p| p.id);
        Ok(json!({"active":self.profile.id,"profiles":profiles}))
    }

    pub(super) fn create_profile(&self, name: String, profile_id: Option<Uuid>) -> Result<Value> {
        let name = name.trim();
        if self.primary == Path::new(":memory:") || name.is_empty() || name.chars().count() > 64 {
            return Err(error(
                "invalid_request",
                "请使用文件数据库和 1 至 64 字的用户名称",
            ));
        }
        let id = profile_id.unwrap_or_else(Uuid::new_v4);
        let dir = self.profile_dir();
        fs::create_dir_all(&dir).map_err(|e| storage(e.to_string()))?;
        let path = dir.join(format!("{id}.db"));
        if id == self.default_profile.id || path.exists() || id.is_nil() {
            return Err(error("profile_exists", "用户编号无效或已存在"));
        }
        let temp = tempfile::tempdir_in(&dir).map_err(|e| storage(e.to_string()))?;
        let staging = temp.path().join("new.db");
        let store = Store::open(&staging).map_err(storage)?;
        let p = init(
            &store,
            Some(Profile {
                id,
                name: name.into(),
            }),
        )?;
        drop(store);
        // Publish only a closed, initialized database. Never overwrite another profile.
        tempfile::TempPath::try_from_path(staging)
            .map_err(|e| storage(e.to_string()))?
            .persist_noclobber(&path)
            .map_err(|e| storage(e.to_string()))?;
        Ok(json!(p))
    }

    pub(super) fn select_profile(&mut self, id: Uuid) -> Result<Value> {
        if id != self.profile.id {
            let path = if id == self.default_profile.id {
                self.primary.clone()
            } else {
                self.profile_dir().join(format!("{id}.db"))
            };
            if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
                return Err(error("not_found", "找不到用户数据库"));
            }
            let store = Store::open_existing(&path).map_err(storage)?;
            let p = identity(&store.db)?;
            if p.id != id {
                return Err(storage("用户库编号不一致".into()));
            }
            let data = store.load().map_err(storage)?;
            self.session = None;
            self.draft = None;
            self.quick_index = None;
            self.data = data;
            self.store = store;
            self.profile = p;
        }
        Ok(json!(self.profile))
    }
}
