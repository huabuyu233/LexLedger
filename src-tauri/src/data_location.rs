use crate::store::Library;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

const DB_NAME: &str = "user_data.db";

pub struct DataLocation {
    pub library: Library,
    pub dir: PathBuf,
    pointer: PathBuf,
}

impl DataLocation {
    pub fn open(
        default: PathBuf,
        pointer: PathBuf,
        legacy: Option<PathBuf>,
    ) -> Result<Self, String> {
        let configured = match fs::read_to_string(&pointer) {
            Ok(text) => Some(serde_json::from_str::<PathBuf>(&text).map_err(error)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(error(e)),
        };
        let dir = configured.clone().unwrap_or_else(|| {
            if !default.join(DB_NAME).exists() {
                if let Some(old) = legacy.filter(|p| p.join(DB_NAME).is_file()) {
                    return old;
                }
            }
            default
        });
        let library = if configured.is_some() {
            Library::open_existing(&dir.join(DB_NAME))
                .map_err(|e| format!("无法打开已配置的数据目录 {}：{e}", dir.display()))?
        } else {
            fs::create_dir_all(&dir).map_err(error)?;
            Library::open(&dir.join(DB_NAME)).map_err(error)?
        };
        Ok(Self {
            library,
            dir,
            pointer,
        })
    }

    pub fn change(&mut self, dir: PathBuf, existing: bool) -> Result<(), String> {
        if !dir.is_absolute() {
            return Err("请选择完整的本地文件夹路径。".into());
        }
        if dir.canonicalize().ok() == self.dir.canonicalize().ok() {
            return Ok(());
        }
        let destination = dir.join(DB_NAME);
        let next = if existing {
            if !destination.is_file() {
                return Err("所选文件夹中没有 user_data.db。".into());
            }
            Library::open_existing(&destination).map_err(error)?
        } else {
            if destination.exists() {
                return Err("该文件夹已有学习数据，请选择其他目录或使用「打开已有数据」。".into());
            }
            fs::create_dir_all(&dir).map_err(error)?;
            self.library.copy_to(&destination)?
        };
        // Commit the pointer before changing the live connection. The source stays intact.
        write_pointer(&self.pointer, &dir)?;
        self.library = next;
        self.dir = dir;
        Ok(())
    }
}

fn write_pointer(file: &Path, dir: &Path) -> Result<(), String> {
    fs::create_dir_all(file.parent().ok_or("无效的配置路径")?).map_err(error)?;
    let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
    let result = (|| {
        let mut handle = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temporary)
            .map_err(error)?;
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
