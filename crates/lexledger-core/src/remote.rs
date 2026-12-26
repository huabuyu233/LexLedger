//! Auth material is supplied per call by the native client. Never serialize or log it.
use super::*;
use reqwest::{Client, Method, StatusCode, Url};
use russh::{
    client,
    keys::{decode_secret_key, HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
};
use russh_sftp::client::SftpSession;
use std::{sync::Arc, time::Duration};
use tokio::io::AsyncReadExt;
#[path = "directories.rs"]
mod directories;
pub(crate) use directories::Location;

pub(super) const MAX_PACK: usize = 16 * 1024 * 1024;
#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "lowercase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Target {
    #[cfg(windows)]
    OpenSsh { alias: String, directory: String },
    Webdav {
        url: String,
        username: String,
        password: String,
        #[serde(default)]
        allow_http: bool,
    },
    Sftp {
        host: String,
        #[serde(default = "ssh_port")]
        port: u16,
        directory: String,
        username: String,
        host_key_sha256: String,
        password: Option<String>,
        private_key: Option<String>,
        passphrase: Option<String>,
    },
}
fn ssh_port() -> u16 {
    22
}
fn bad_target() -> ApiError {
    error("invalid_target", "请检查服务器地址、账号、目录及认证选项")
}
fn network<E>(_: E) -> ApiError {
    error("sync_network", "同步服务器连接或文件操作失败")
}
fn status(code: StatusCode) -> ApiError {
    match code.as_u16() {
        401 | 403 => error("sync_auth", "WebDAV 认证失败或没有目录权限"),
        409 | 412 => error(
            "sync_race",
            "远程目录不存在或有其他设备正在同步，请检查后重试",
        ),
        _ => error(
            "sync_network",
            format!("WebDAV 返回 HTTP {}", code.as_u16()),
        ),
    }
}
fn web_root(url: &str, allow_http: bool) -> Result<Url> {
    let raw = if url.contains("://") {
        url.to_owned()
    } else {
        format!("https://{url}")
    };
    let root = Url::parse(&format!("{}/", raw.trim_end_matches('/'))).map_err(|_| bad_target())?;
    if root.username() != ""
        || root.password().is_some()
        || root.query().is_some()
        || root.fragment().is_some()
        || root.host().is_none()
    {
        return Err(bad_target());
    }
    match root.scheme() {
        "https" => Ok(root),
        "http" if allow_http => Ok(root),
        "http" => Err(error(
            "http_consent_required",
            "HTTP 明文传输账号和学习数据，请明确确认后再使用",
        )),
        _ => Err(bad_target()),
    }
}

pub(super) struct Pinned(String);
impl client::Handler for Pinned {
    type Error = russh::Error;
    async fn check_server_key(
        &mut self,
        server: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        Ok(match server {
            PublicKeyOrCertificate::PublicKey { key, .. } => {
                key.fingerprint(HashAlg::Sha256).to_string() == self.0
            }
            _ => false,
        })
    }
}

pub(super) enum SshConnection {
    Direct(client::Handle<Pinned>),
    #[cfg(windows)]
    OpenSsh(tokio::process::Child),
}

pub(super) enum Remote {
    Dav {
        client: Client,
        root: Url,
        user: String,
        password: String,
    },
    Ssh {
        connection: SshConnection,
        files: SftpSession,
        dir: String,
    },
}
impl Target {
    pub(super) async fn connect(self, location: Location<'_>) -> Result<(String, Remote)> {
        match self {
            #[cfg(windows)]
            Target::OpenSsh { alias, directory } => {
                if directory.is_empty() || directory.contains('\0') {
                    return Err(bad_target());
                }
                let (child, files) = openssh::connect(&alias).await?;
                let dir = location.ssh_dir(&files, &directory).await?;
                let id = stable_id("openssh", &json!([alias, dir]).to_string());
                Ok((
                    id,
                    Remote::Ssh {
                        connection: SshConnection::OpenSsh(child),
                        files,
                        dir,
                    },
                ))
            }
            Target::Webdav {
                url,
                username,
                password,
                allow_http,
            } => {
                let root = web_root(url.trim(), allow_http)?;
                if username.is_empty() || username.contains(':') {
                    return Err(bad_target());
                }
                let client = Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(45))
                    .build()
                    .map_err(network)?;
                let root = location
                    .dav_dir(&client, root, &username, &password)
                    .await?;
                let id = stable_id("webdav", &json!([root.as_str(), username]).to_string());
                Ok((
                    id,
                    Remote::Dav {
                        client,
                        root,
                        user: username,
                        password,
                    },
                ))
            }
            Target::Sftp {
                host,
                port,
                directory,
                username,
                host_key_sha256,
                password,
                private_key,
                passphrase,
            } => {
                if host.is_empty()
                    || host.contains('/')
                    || port == 0
                    || directory.is_empty()
                    || directory.contains('\0')
                    || username.is_empty()
                    || !host_key_sha256.starts_with("SHA256:")
                    || host_key_sha256.len() != 50
                    || password.is_some() == private_key.is_some()
                    || (password.is_some() && passphrase.is_some())
                {
                    return Err(bad_target());
                }
                let mut config = client::Config::default();
                config.inactivity_timeout = Some(Duration::from_secs(45));
                let mut conn = client::connect(
                    Arc::new(config),
                    (host.as_str(), port),
                    Pinned(host_key_sha256),
                )
                .await
                .map_err(|_| {
                    error(
                        "ssh_connect",
                        "无法建立 SSH 连接，请核对地址和服务器主机密钥指纹",
                    )
                })?;
                let auth = if let Some(private_key) = private_key {
                    let key = decode_secret_key(
                        &private_key,
                        passphrase.as_deref().filter(|s| !s.is_empty()),
                    )
                    .map_err(|_| error("ssh_key", "无法读取 SSH 私钥，请核对私钥及其口令"))?;
                    let hash = conn
                        .best_supported_rsa_hash()
                        .await
                        .map_err(network)?
                        .flatten();
                    conn.authenticate_publickey(
                        username.clone(),
                        PrivateKeyWithHashAlg::new(Arc::new(key), hash),
                    )
                    .await
                } else {
                    conn.authenticate_password(username.clone(), password.ok_or_else(bad_target)?)
                        .await
                }
                .map_err(network)?;
                if !auth.success() {
                    return Err(error("sync_auth", "SFTP 认证失败"));
                }
                let ch = conn.channel_open_session().await.map_err(network)?;
                ch.request_subsystem(true, "sftp").await.map_err(network)?;
                let files = SftpSession::new(ch.into_stream()).await.map_err(network)?;
                let dir = location.ssh_dir(&files, &directory).await?;
                let id = stable_id("sftp", &json!([host, port, dir, username]).to_string());
                Ok((
                    id,
                    Remote::Ssh {
                        connection: SshConnection::Direct(conn),
                        files,
                        dir,
                    },
                ))
            }
        }
    }
}

impl Remote {
    // Best effort: older DAV services do not always implement HEAD.
    pub(super) async fn modified_ms(&self, name: &str) -> Option<i64> {
        match self {
            Self::Dav {
                client,
                root,
                user,
                password,
            } => {
                let response = client
                    .head(root.join(name).ok()?)
                    .basic_auth(user, Some(password))
                    .timeout(Duration::from_secs(3))
                    .send()
                    .await
                    .ok()?
                    .error_for_status()
                    .ok()?;
                let date = response
                    .headers()
                    .get(reqwest::header::LAST_MODIFIED)?
                    .to_str()
                    .ok()?;
                chrono::DateTime::parse_from_rfc2822(date)
                    .ok()
                    .map(|time| time.timestamp_millis())
            }
            Self::Ssh { files, dir, .. } => {
                let attrs = files.metadata(format!("{dir}/{name}")).await.ok()?;
                attrs.mtime.map(|seconds| i64::from(seconds) * 1000)
            }
        }
    }

    pub(super) async fn close(self) {
        if let Self::Ssh {
            files, connection, ..
        } = self
        {
            let _ = files.close().await;
            drop(files);
            let timeout = Duration::from_secs(2);
            match connection {
                SshConnection::Direct(conn) => {
                    let _ = conn
                        .disconnect(russh::Disconnect::ByApplication, "", "")
                        .await;
                    // Let the queued disconnect flush before the executor is dropped.
                    let _ = tokio::time::timeout(timeout, conn).await;
                }
                #[cfg(windows)]
                SshConnection::OpenSsh(mut child) => {
                    let _ = tokio::time::timeout(timeout, child.wait()).await;
                }
            }
        }
    }
    pub(super) async fn get(&self, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        let mut data = Vec::new();
        match self {
            Self::Dav {
                client,
                root,
                user,
                password,
            } => {
                let mut response = client
                    .get(root.join(name).map_err(network)?)
                    .basic_auth(user, Some(password))
                    .header("Cache-Control", "no-cache")
                    .send()
                    .await
                    .map_err(network)?;
                match response.status() {
                    StatusCode::NOT_FOUND => return Ok(None),
                    StatusCode::OK => {}
                    code => return Err(status(code)),
                }
                while let Some(chunk) = response.chunk().await.map_err(network)? {
                    if data.len() + chunk.len() > limit {
                        return Err(error("sync_size", "远程文件过大"));
                    }
                    data.extend_from_slice(&chunk);
                }
            }
            Self::Ssh { files, dir, .. } => {
                let path = format!("{dir}/{name}");
                if !files.try_exists(path.clone()).await.map_err(network)? {
                    return Ok(None);
                }
                files
                    .open(path)
                    .await
                    .map_err(network)?
                    .take((limit + 1) as u64)
                    .read_to_end(&mut data)
                    .await
                    .map_err(network)?;
                if data.len() > limit {
                    return Err(error("sync_size", "远程文件过大"));
                }
            }
        }
        Ok(Some(data))
    }

    // Only publish a completed temporary file. Both operations must refuse
    // replacement of an existing sequence number by a concurrent writer.
    pub(super) async fn publish(&self, name: &str, data: Vec<u8>) -> Result<()> {
        let tmp = format!("lexledger-{}.part", Uuid::new_v4());
        match self {
            Self::Dav {
                client,
                root,
                user,
                password,
            } => {
                let url = root.join(&tmp).map_err(network)?;
                let put = client
                    .put(url.clone())
                    .basic_auth(user, Some(password))
                    .header("If-None-Match", "*")
                    .body(data)
                    .send()
                    .await
                    .map_err(network)?;
                if !put.status().is_success() {
                    return Err(status(put.status()));
                }
                let result = client
                    .request(Method::from_bytes(b"MOVE").map_err(network)?, url.clone())
                    .basic_auth(user, Some(password))
                    .header("Destination", root.join(name).map_err(network)?.as_str())
                    .header("Overwrite", "F")
                    .send()
                    .await
                    .map_err(network)?;
                if !result.status().is_success() {
                    let _ = client
                        .delete(url)
                        .basic_auth(user, Some(password))
                        .send()
                        .await;
                    return Err(status(result.status()));
                }
            }
            Self::Ssh { files, dir, .. } => {
                let path = format!("{dir}/{tmp}");
                files.write(path.clone(), &data).await.map_err(network)?;
                if files
                    .rename(path.clone(), format!("{dir}/{name}"))
                    .await
                    .is_err()
                {
                    let _ = files.remove_file(path).await;
                    return Err(error(
                        "sync_race",
                        "SFTP 发布失败，请检查目录权限或稍后重新同步",
                    ));
                }
            }
        }
        Ok(())
    }
}

#[test]
fn https_is_default_and_plaintext_is_explicit() {
    assert_eq!(
        web_root("example.org/dav", false).unwrap().as_str(),
        "https://example.org/dav/"
    );
    assert_eq!(
        web_root("http://example.org", false).unwrap_err().code,
        "http_consent_required"
    );
    assert!(web_root("http://example.org", true).is_ok());
    assert!(web_root("https://user:secret@example.org", true).is_err());
}
