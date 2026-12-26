use lexledger_core::service::Core;
use rusqlite::{Connection, OpenFlags};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

const DB_NAME: &str = "user_data.db";
const LEXICON_NAME: &str = "base_lexicon.db";
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

pub struct DataLocation {
    pub core: Core,
    pub dir: PathBuf,
    pointer: PathBuf,
}

impl AsMut<Core> for DataLocation {
    fn as_mut(&mut self) -> &mut Core {
        &mut self.core
    }
}

impl DataLocation {
    pub fn open(
        default: PathBuf,
        pointer: PathBuf,
        legacy: Option<PathBuf>,
    ) -> Result<Self, String> {
        let configured = match fs::read_to_string(&pointer) {
            Ok(text) => Some(serde_json::from_str::<PathBuf>(&text).map_err(error)?),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(error(e)),
        };

        let (dir, existing) = if let Some(dir) = configured {
            if !dir.is_absolute() {
                return Err("已配置的数据目录不是完整路径。".into());
            }
            (dir, true)
        } else if path_present(&default.join(DB_NAME))? {
            (default, true)
        } else if let Some(old) = legacy {
            if path_present(&old.join(DB_NAME))? {
                (old, true)
            } else {
                (default, false)
            }
        } else {
            (default, false)
        };

        let core = if existing {
            Core::open_existing(&dir.join(DB_NAME), &dir.join(LEXICON_NAME))
                .map_err(|e| format!("无法打开数据目录 {}：{}", dir.display(), e.message))?
        } else {
            // A missing main file alongside other database files is not a new installation.
            ensure_no_user_files(&dir)?;
            if path_present(&dir.join(LEXICON_NAME))? {
                return Err("数据目录存在内置词库，但缺少 user_data.db。请检查目录。".into());
            }
            fs::create_dir_all(&dir).map_err(error)?;
            Core::open(&dir.join(DB_NAME), &dir.join(LEXICON_NAME)).map_err(|e| e.message)?
        };
        Ok(Self { core, dir, pointer })
    }

    pub fn change(&mut self, dir: PathBuf, existing: bool) -> Result<(), String> {
        if !dir.is_absolute() {
            return Err("请选择完整的本地文件夹路径。".into());
        }
        if let (Ok(a), Ok(b)) = (dir.canonicalize(), self.dir.canonicalize()) {
            if a == b {
                return Ok(());
            }
        }

        // Nothing changes in the running core until every database is ready and
        // the pointer has been committed.
        let mut created = Vec::new();
        let mut created_profiles = None;
        let result = (|| {
            if existing {
                if !dir.join(DB_NAME).is_file() {
                    return Err("所选文件夹中没有 user_data.db。".into());
                }
            } else {
                ensure_no_user_files(&dir)?;
                if path_present(&dir.join(LEXICON_NAME))? {
                    return Err("该文件夹已有内置词库，请选择其他目录或打开已有数据。".into());
                }
                fs::create_dir_all(&dir).map_err(error)?;
                self.copy_databases(&dir, &mut created, &mut created_profiles)?;
            }
            let mut next = Core::open_existing(&dir.join(DB_NAME), &dir.join(LEXICON_NAME))
                .map_err(|e| e.message)?;
            validate_profiles(&mut next)?;
            write_pointer(&self.pointer, &dir)?;
            Ok(next)
        })();

        match result {
            Ok(next) => {
                self.core = next;
                self.dir = dir;
                Ok(())
            }
            Err(e) => {
                // Only remove files reserved by this operation. Never recurse
                // through a directory that may contain someone else's data.
                for path in created.iter().rev() {
                    let _ = fs::remove_file(path);
                }
                if let Some(profiles) = created_profiles {
                    let _ = fs::remove_dir(profiles);
                }
                Err(e)
            }
        }
    }

    fn copy_databases(
        &self,
        destination: &Path,
        created: &mut Vec<PathBuf>,
        created_profiles: &mut Option<PathBuf>,
    ) -> Result<(), String> {
        let profiles = profiles_path(&self.dir);
        let profile_files = profile_files(&profiles)?;
        let mut sources = vec![
            (self.dir.join(DB_NAME), destination.join(DB_NAME)),
            (self.dir.join(LEXICON_NAME), destination.join(LEXICON_NAME)),
        ];
        let dest_profiles = profiles_path(destination);
        for name in &profile_files {
            sources.push((profiles.join(name), dest_profiles.join(name)));
        }

        // Keep read-only connections open throughout the operation. VACUUM
        // INTO includes committed WAL pages. data_version detects concurrent
        // changes made by another connection during the copy.
        let mut snapshots = Vec::new();
        for (source, target) in sources {
            let db = Connection::open_with_flags(&source, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|e| format!("无法读取 {}：{e}", source.display()))?;
            db.busy_timeout(Duration::from_secs(5)).map_err(error)?;
            db.execute_batch("PRAGMA trusted_schema=OFF;")
                .map_err(error)?;
            let version = data_version(&db)?;
            snapshots.push((db, version, target));
        }
        if !profile_files.is_empty() {
            fs::create_dir(&dest_profiles).map_err(error)?;
            *created_profiles = Some(dest_profiles);
        }
        for (db, _, target) in &snapshots {
            snapshot_database(db, target)?;
            created.push(target.clone());
        }
        for (db, version, _) in &snapshots {
            if data_version(db)? != *version {
                return Err("复制期间学习数据发生变化，请关闭其他窗口后重试。".into());
            }
        }
        if profile_files != self::profile_files(&profiles)? {
            return Err("复制期间用户列表发生变化，请关闭其他窗口后重试。".into());
        }
        Ok(())
    }
}

fn validate_profiles(core: &mut Core) -> Result<(), String> {
    fn request(
        core: &mut Core,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let input = serde_json::json!({"apiVersion": 1, "method": method, "params": params});
        let reply: serde_json::Value =
            serde_json::from_str(&core.call_json(&input.to_string())).map_err(error)?;
        if reply["ok"] != true {
            return Err(reply["error"]["message"]
                .as_str()
                .unwrap_or("无法验证用户库。")
                .into());
        }
        Ok(reply["result"].clone())
    }
    let list = request(core, "list_profiles", serde_json::json!({}))?;
    let active = list["active"].as_str().ok_or("用户列表无效。")?.to_owned();
    let profiles = list["profiles"].as_array().ok_or("用户列表无效。")?;
    for profile in profiles {
        let id = profile["id"].as_str().ok_or("用户编号无效。")?;
        if id != active {
            request(core, "select_profile", serde_json::json!({"profileId": id}))?;
        }
    }
    request(
        core,
        "select_profile",
        serde_json::json!({"profileId": active}),
    )?;
    Ok(())
}

fn profiles_path(dir: &Path) -> PathBuf {
    let mut name = dir.join(DB_NAME).into_os_string();
    name.push(".profiles");
    name.into()
}

fn profile_files(dir: &Path) -> Result<Vec<std::ffi::OsString>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(error(e)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(error)?;
        if entry
            .path()
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("db"))
        {
            if !entry.file_type().map_err(error)?.is_file() {
                return Err(format!("用户库不是普通文件：{}", entry.path().display()));
            }
            files.push(entry.file_name());
        }
    }
    files.sort();
    Ok(files)
}

fn data_version(db: &Connection) -> Result<i64, String> {
    db.pragma_query_value(None, "data_version", |row| row.get(0))
        .map_err(error)
}

fn snapshot_database(db: &Connection, target: &Path) -> Result<(), String> {
    let target_str = target.to_str().ok_or("无效的数据路径。")?;
    // Reserve the target first so SQLite can never overwrite an existing file.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(error)?;
    let result = (|| {
        db.execute("VACUUM INTO ?1", [target_str]).map_err(error)?;
        let copied =
            Connection::open_with_flags(target, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(error)?;
        let check: String = copied
            .pragma_query_value(None, "quick_check", |row| row.get(0))
            .map_err(error)?;
        if check != "ok" {
            return Err(format!("数据库完整性检查失败：{check}"));
        }
        drop(copied);
        OpenOptions::new()
            .write(true)
            .open(target)
            .map_err(error)?
            .sync_all()
            .map_err(error)
    })();
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
}

fn path_present(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(error(e)),
    }
}

fn ensure_no_user_files(dir: &Path) -> Result<(), String> {
    for path in [
        dir.join(DB_NAME),
        dir.join(format!("{DB_NAME}-wal")),
        dir.join(format!("{DB_NAME}-shm")),
        dir.join(format!("{DB_NAME}-journal")),
        profiles_path(dir),
    ] {
        if path_present(&path)? {
            return Err("该文件夹已有学习数据，请选择其他目录或使用「打开已有数据」。".into());
        }
    }
    Ok(())
}

fn write_pointer(file: &Path, dir: &Path) -> Result<(), String> {
    let parent = file.parent().ok_or("无效的配置路径")?;
    fs::create_dir_all(parent).map_err(error)?;
    let (temporary, mut handle) = loop {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temporary = file.with_extension(format!("{}.{}.tmp", std::process::id(), id));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(handle) => break (temporary, handle),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(error(e)),
        }
    };
    let result = (|| {
        handle
            .write_all(&serde_json::to_vec(dir).map_err(error)?)
            .map_err(error)?;
        handle.sync_all().map_err(error)?;
        drop(handle);
        fs::rename(&temporary, file).map_err(error)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn call(location: &mut DataLocation, method: &str, params: Value) -> Value {
        let request = json!({"apiVersion": 1, "method": method, "params": params});
        let response: Value =
            serde_json::from_str(&location.core.call_json(&request.to_string())).unwrap();
        assert_eq!(response["ok"], true, "{response}");
        response["result"].clone()
    }

    #[test]
    fn migrates_and_copies_all_profiles_with_wal_before_switching() {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("legacy");
        let default = temp.path().join("default");
        let pointer = temp.path().join("location.json");
        fs::create_dir(&old).unwrap();
        let old_db = old.join(DB_NAME);
        let legacy = Connection::open(&old_db).unwrap();
        legacy
            .execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE records(id TEXT PRIMARY KEY, data TEXT NOT NULL);
                 CREATE TABLE meta(id INTEGER PRIMARY KEY, rev INTEGER NOT NULL);
                 INSERT INTO meta VALUES(1,7);
                 INSERT INTO records VALUES('w:bank','{\"note\":\"河岸\",\"cut\":true}');",
            )
            .unwrap();
        drop(legacy);
        let mut location =
            DataLocation::open(default.clone(), pointer.clone(), Some(old.clone())).unwrap();
        assert_eq!(location.dir, old);
        let migrated =
            Connection::open_with_flags(&old_db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let revision: i64 = migrated
            .query_row("SELECT revision FROM core_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(revision, 7);
        drop(migrated);
        assert!(fs::read_dir(&old)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".backup.db")));

        let first = "11111111-1111-4111-8111-111111111111";
        let second = "22222222-2222-4222-8222-222222222222";
        call(
            &mut location,
            "create_profile",
            json!({"name":"甲","profileId":first}),
        );
        call(
            &mut location,
            "create_profile",
            json!({"name":"乙","profileId":second}),
        );
        let profile = profiles_path(&old).join(format!("{first}.db"));
        assert!(profile.is_file());
        let writer =
            Connection::open_with_flags(&profile, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        writer
            .execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE wal_probe(value TEXT);
                 INSERT INTO wal_probe VALUES('committed in WAL');",
            )
            .unwrap();
        let mut wal_name = profile.as_os_str().to_owned();
        wal_name.push("-wal");
        assert!(PathBuf::from(wal_name).is_file());

        let destination = temp.path().join("new");
        location.change(destination.clone(), false).unwrap();
        assert_eq!(location.dir, destination);
        assert!(old_db.is_file());
        assert!(profile.is_file());
        assert!(profiles_path(&destination)
            .join(format!("{second}.db"))
            .is_file());
        let copied = Connection::open_with_flags(
            profiles_path(&destination).join(format!("{first}.db")),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let value: String = copied
            .query_row("SELECT value FROM wal_probe", [], |r| r.get(0))
            .unwrap();
        assert_eq!(value, "committed in WAL");
        drop(copied);
        let profiles = call(&mut location, "list_profiles", json!({}));
        assert_eq!(profiles["profiles"].as_array().unwrap().len(), 3);
        assert!(location.change(old.clone(), false).is_err());
        location.change(old.clone(), true).unwrap();
        assert_eq!(location.dir, old);
        drop(location);
        drop(writer);

        let reopened = DataLocation::open(default, pointer, None).unwrap();
        assert_eq!(reopened.dir, old);
    }

    #[test]
    fn invalid_pointer_never_creates_a_database() {
        let temp = tempfile::tempdir().unwrap();
        let default = temp.path().join("default");
        let missing = temp.path().join("missing");
        let pointer = temp.path().join("location.json");
        fs::write(&pointer, serde_json::to_vec(&missing).unwrap()).unwrap();
        assert!(DataLocation::open(default.clone(), pointer.clone(), None).is_err());
        assert!(!missing.exists());
        assert!(!default.exists());
        fs::write(&pointer, "not json").unwrap();
        assert!(DataLocation::open(default.clone(), pointer, None).is_err());
        assert!(!default.exists());
    }

    #[test]
    fn pointer_failure_keeps_live_location_and_source() {
        let temp = tempfile::tempdir().unwrap();
        let original = temp.path().join("original");
        let pointer = temp.path().join("location.json");
        let mut location = DataLocation::open(original.clone(), pointer, None).unwrap();
        let blocked = temp.path().join("not-a-directory");
        fs::write(&blocked, "block").unwrap();
        location.pointer = blocked.join("location.json");
        let destination = temp.path().join("destination");
        assert!(location.change(destination.clone(), false).is_err());
        assert_eq!(location.dir, original);
        assert!(original.join(DB_NAME).is_file());
        assert!(!destination.join(DB_NAME).exists());
        assert!(!destination.join(LEXICON_NAME).exists());
        let profiles = call(&mut location, "list_profiles", json!({}));
        assert_eq!(profiles["profiles"].as_array().unwrap().len(), 1);
    }
}
