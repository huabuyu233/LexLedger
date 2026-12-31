//! Detached network work. The owner of the open database is borrowed only for
//! a consistent local snapshot, due-time check, and a short final checkpoint.
use super::{
    remote::{Location, Target},
    *,
};
use flate2::{write::GzEncoder, Compression};
use std::{future::Future, time::Duration};

// A single live reactor keeps pooled HTTPS sockets and SFTP channels usable
// between short foreground requests and background prefetches.
pub(super) fn runtime() -> Result<&'static tokio::runtime::Runtime> {
    static RUNTIME: std::sync::OnceLock<std::io::Result<tokio::runtime::Runtime>> =
        std::sync::OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
        })
        .as_ref()
        .map_err(|e| storage(e.to_string()))
}

pub(super) fn run<F: Future<Output = Result<Value>> + Send>(seconds: u64, job: F) -> Result<Value> {
    std::thread::scope(|s| {
        s.spawn(move || {
            let rt = runtime()?;
            rt.block_on(async {
                tokio::time::timeout(Duration::from_secs(seconds), job)
                    .await
                    .map_err(|_| error("sync_timeout", "连接超时，请重试"))?
            })
        })
        .join()
        .map_err(|_| error("sync_failed", "文件服务器任务异常"))?
    })
}

pub(super) fn browse(target: Target, path: String, create: Option<String>) -> Result<Value> {
    run(30, async move {
        let (_, remote) = target.connect(Location::Browse(&path)).await?;
        let result = remote.directory(&path, create).await;
        remote.close().await;
        result
    })
}

fn db_error(e: rusqlite::Error) -> ApiError {
    storage(e.to_string())
}
fn file_name(at: i64, id: Uuid) -> String {
    format!("lexledger-backup-{at}-{id}.db.gz")
}
fn history(core: &Core, key: &str) -> Result<Vec<(i64, Uuid)>> {
    let db = &core.store.db;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS cloud_backups(
        target TEXT NOT NULL, created_ms INTEGER NOT NULL, id TEXT PRIMARY KEY)",
    )
    .map_err(db_error)?;
    let mut stmt=db.prepare("SELECT created_ms,id FROM cloud_backups WHERE target=?1 ORDER BY created_ms DESC,rowid DESC").map_err(db_error)?;
    let rows = stmt
        .query_map([key], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(db_error)?;
    rows.map(|r| {
        let (at, id) = r.map_err(db_error)?;
        Ok((
            at,
            Uuid::parse_str(&id).map_err(|_| storage("本地备份记录异常".into()))?,
        ))
    })
    .collect()
}

pub(super) fn backup(
    db: &mut impl Access,
    target: Target,
    directory: String,
    interval: u32,
    keep: usize,
    force: bool,
) -> Result<Value> {
    if !matches!(interval, 1 | 6 | 24 | 168) || !(1..=90).contains(&keep) {
        return Err(error("invalid_schedule", "请检查备份频率和保留数量"));
    }
    // The schedule is local, scoped to one endpoint and path. Never persist credentials.
    let path = directory.trim().trim_end_matches('/');
    let key = stable_id(
        "backup",
        &match &target {
            Target::Onedrive { root_id, .. } => json!(["onedrive", root_id, path]),
            Target::Jianguoyun { username, .. } => {
                json!(["dav", "https://dav.jianguoyun.com/dav", username, path])
            }
            Target::Webdav { url, username, .. } => {
                json!(["dav", url.trim_end_matches('/'), username, path])
            }
            Target::Sftp {
                host,
                port,
                username,
                ..
            } => json!(["sftp", host, port, username, path]),
            #[cfg(windows)]
            Target::OpenSsh { alias, .. } => json!(["openssh", alias, path]),
        }
        .to_string(),
    );
    let (profile, previous) = db.with(|c| Ok((c.profile.id, history(c, &key)?)))?;
    if let Some((last, _)) = previous.first() {
        let due = last.saturating_add(i64::from(interval) * 3_600_000);
        if !force && now() < due {
            return Ok(json!({"status":"waiting","lastMs":last,"nextMs":due}));
        }
    }
    let tmp = tempfile::tempdir().map_err(|e| storage(e.to_string()))?;
    let snapshot = tmp.path().join("backup.db");
    db.with(|c| {
        if c.profile.id != profile {
            return Err(error("sync_stale", "词库已切换，请重试"));
        }
        c.store.copy_to(&snapshot).map_err(storage)
    })?;
    let mut file = std::fs::File::open(snapshot).map_err(|e| storage(e.to_string()))?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    std::io::copy(&mut file, &mut encoder).map_err(|e| storage(e.to_string()))?;
    let bytes = encoder.finish().map_err(|e| storage(e.to_string()))?;
    let size = bytes.len();
    let at = now();
    let id = Uuid::new_v4();
    let name = file_name(at, id);
    run(180, async move {
        let (_, remote) = target.connect(Location::Backup(&directory)).await?;
        let result=async{
            remote.publish(&name,bytes).await?;
            // Only prune exact UUIDs this local database published successfully.
            // Never infer ownership from a remote filename or a listing.
            db.with(|c|{
                if c.profile.id!=profile{return Err(error("sync_stale","词库已切换，已停止清理旧备份"))}
                c.store.db.execute("INSERT INTO cloud_backups(target,created_ms,id) VALUES(?1,?2,?3)",rusqlite::params![key,at,id.to_string()]).map_err(db_error)?;
                Ok(())
            })?;
            let mut pending=0;
            for (time,old) in previous.into_iter().skip(keep-1){
                if remote.remove_backup(&file_name(time,old)).await.is_err(){pending+=1;continue}
                db.with(|c|{
                    if c.profile.id==profile{
                        c.store.db.execute("DELETE FROM cloud_backups WHERE target=?1 AND id=?2",rusqlite::params![key,old.to_string()]).map_err(db_error)?;
                    }
                    Ok(())
                })?;
            }
            Ok(json!({"status":"uploaded","lastMs":at,"nextMs":at+i64::from(interval)*3_600_000,"name":name,"uploadedBytes":size,"cleanupPending":pending}))
        }.await;
        remote.close().await;
        result
    })
}
