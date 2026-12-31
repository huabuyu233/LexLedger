//! A server stores the connection root. Each consumer chooses its own folder.
//! Legacy targets already include their complete directory.
use super::*;
use percent_encoding::percent_decode_str;

#[derive(Clone, Copy)]
pub(crate) enum Location<'a> {
    Legacy,
    Browse(&'a str),
    Sync(&'a str),
    Backup(&'a str),
}

fn invalid_path() -> ApiError {
    error(
        "invalid_directory",
        "请检查目录路径，不能包含网址、反斜杠、. 或 .. 路径段",
    )
}
fn name_ok(s: &str) -> bool {
    !s.trim().is_empty()
        && !matches!(s, "." | "..")
        && !s.contains(['/', '\\'])
        && !s.chars().any(char::is_control)
}
pub(super) fn segments(input: &str) -> Result<Vec<&str>> {
    let v: Vec<_> = input.split('/').filter(|s| !s.is_empty()).collect();
    if input.contains("://") || input.len() > 4096 || v.len() > 128 || !v.iter().all(|s| name_ok(s))
    {
        return Err(invalid_path());
    }
    Ok(v)
}
fn child(root: &Url, item: &str) -> Result<Url> {
    if !name_ok(item) {
        return Err(invalid_path());
    }
    let mut url = root.clone();
    url.path_segments_mut()
        .map_err(|_| invalid_path())?
        .pop_if_empty()
        .push(item)
        .push("");
    Ok(url)
}
pub(super) fn duplicate() -> ApiError {
    error("folder_exists", "该目录下已有同名文件或文件夹")
}

impl Location<'_> {
    pub(super) fn spec(&self) -> (&str, bool) {
        match self {
            Self::Legacy => ("", false),
            Self::Browse(s) => (s, false),
            Self::Sync(s) if s.trim().is_empty() => ("单词簿/同步", true),
            Self::Backup(s) if s.trim().is_empty() => ("单词簿/备份", true),
            Self::Backup(s) | Self::Sync(s) => (s.trim(), false),
        }
    }

    pub(super) async fn dav_dir(
        self,
        client: &Client,
        mut root: Url,
        user: &str,
        password: &str,
    ) -> Result<Url> {
        let (path, create) = self.spec();
        for item in segments(path)? {
            root = child(&root, item)?;
            if create {
                match dav_stat(client, &root, user, password).await? {
                    true => (),
                    false => dav_mkdir(client, &root, user, password, true).await?,
                }
            }
        }
        if !create
            && matches!(self, Self::Sync(_) | Self::Backup(_))
            && !dav_stat(client, &root, user, password).await?
        {
            return Err(error("missing_directory", "目录不存在，请先浏览并新建目录"));
        }
        Ok(root)
    }
    pub(super) async fn ssh_dir(self, files: &SftpSession, legacy: &str) -> Result<String> {
        let (requested, create) = self.spec();
        let dir = if matches!(self, Self::Legacy) {
            legacy.trim_end_matches('/').to_owned()
        } else {
            let mut dir = String::new();
            if create || requested.is_empty() {
                let home = files.canonicalize(".").await.map_err(network)?;
                if !home.starts_with('/') {
                    return Err(invalid_path());
                }
                dir = home.trim_end_matches('/').to_owned();
            } else if !requested.starts_with('/') {
                return Err(error("invalid_directory", "SFTP 请使用以 / 开头的绝对路径"));
            }
            for part in segments(requested)? {
                dir.push('/');
                dir.push_str(part);
                if create && !files.try_exists(dir.clone()).await.map_err(network)? {
                    if files.create_dir(dir.clone()).await.is_err()
                        && !files.metadata(dir.clone()).await.is_ok_and(|m| m.is_dir())
                    {
                        return Err(error("ssh_directory", "无法创建默认目录，请选择可写的位置"));
                    }
                }
            }
            dir
        };
        let path = if dir.is_empty() { "/" } else { &dir };
        if !files.metadata(path).await.is_ok_and(|m| m.is_dir()) {
            return Err(error(
                "ssh_directory",
                "无法访问 SFTP 目录，请检查路径和权限",
            ));
        }
        Ok(dir)
    }
}

async fn propfind(
    client: &Client,
    root: &Url,
    user: &str,
    password: &str,
    depth: u16,
) -> Result<reqwest::Response> {
    client
        .request(
            Method::from_bytes(b"PROPFIND").map_err(network)?,
            root.clone(),
        )
        .basic_auth(user, Some(password))
        .header("Depth", depth)
        .header("Content-Type", "application/xml; charset=utf-8")
        .body(r#"<D:propfind xmlns:D="DAV:"><D:prop><D:resourcetype/></D:prop></D:propfind>"#)
        .send()
        .await
        .map_err(network)
}
async fn dav_stat(client: &Client, root: &Url, user: &str, password: &str) -> Result<bool> {
    let response = propfind(client, root, user, password, 0).await?;
    match response.status() {
        StatusCode::NOT_FOUND => Ok(false),
        StatusCode::MULTI_STATUS | StatusCode::OK => {
            Ok(dav_items(response).await?.iter().any(DavItem::is_dir))
        }
        code => Err(status(code)),
    }
}
async fn dav_mkdir(
    client: &Client,
    root: &Url,
    user: &str,
    password: &str,
    allow_existing: bool,
) -> Result<()> {
    let response = client
        .request(Method::from_bytes(b"MKCOL").map_err(network)?, root.clone())
        .basic_auth(user, Some(password))
        .send()
        .await
        .map_err(network)?;
    match response.status() {
        StatusCode::CREATED | StatusCode::OK | StatusCode::NO_CONTENT => Ok(()),
        StatusCode::METHOD_NOT_ALLOWED
            if allow_existing && dav_stat(client, root, user, password).await? =>
        {
            Ok(())
        }
        StatusCode::METHOD_NOT_ALLOWED => Err(duplicate()),
        code => Err(status(code)),
    }
}
#[derive(Deserialize)]
struct DavList {
    #[serde(default, rename = "response")]
    items: Vec<DavItem>,
}
#[derive(Deserialize)]
struct DavItem {
    href: String,
    #[serde(default)]
    propstat: Vec<PropStat>,
}
#[derive(Deserialize)]
struct PropStat {
    status: String,
    prop: Prop,
}
#[derive(Deserialize)]
struct Prop {
    resourcetype: Option<ResourceType>,
}
#[derive(Deserialize)]
struct ResourceType {
    collection: Option<serde::de::IgnoredAny>,
}
impl DavItem {
    fn is_dir(&self) -> bool {
        self.propstat.iter().any(|p| {
            p.status.split_whitespace().nth(1) == Some("200")
                && p.prop
                    .resourcetype
                    .as_ref()
                    .is_some_and(|r| r.collection.is_some())
        })
    }
}
async fn dav_items(mut response: reqwest::Response) -> Result<Vec<DavItem>> {
    if !response.status().is_success() {
        return Err(status(response.status()));
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if data.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err(error("directory_size", "该目录项目过多，请直接粘贴路径"));
        }
        data.extend_from_slice(&chunk);
    }
    let entries: DavList = quick_xml::de::from_reader(data.as_slice())
        .map_err(|_| error("dav_listing", "服务器未返回可识别的 WebDAV 目录列表"))?;
    Ok(entries.items)
}
// Treat href as untrusted metadata. Never use it for authenticated requests.
fn direct_child(root: &Url, href: &str) -> Option<String> {
    let url = root.join(href).ok()?;
    if url.origin() != root.origin() || url.query().is_some() || url.fragment().is_some() {
        return None;
    }
    let decode = |u: &Url| {
        percent_decode_str(u.path())
            .decode_utf8()
            .ok()
            .map(|s| s.into_owned())
    };
    let path = decode(&url)?;
    let name = path.trim_end_matches('/').strip_prefix(&decode(root)?)?;
    name_ok(name).then(|| name.to_owned())
}

impl Remote {
    pub(crate) async fn directory(&self, path: &str, create: Option<String>) -> Result<Value> {
        let new = create.as_deref().map(str::trim);
        if new.is_some_and(|n| !name_ok(n)) {
            return Err(invalid_path());
        }
        let mut names = Vec::new();
        let current = match self {
            Self::Drive(d) => {
                if let Some(n) = new {
                    d.mkdir(n, false).await?
                } else {
                    names = d.list().await?
                }
                format!("/{}", segments(path)?.join("/"))
            }
            Self::Dav {
                client,
                root,
                user,
                password,
            } => {
                if let Some(n) = new {
                    dav_mkdir(client, &child(root, n)?, user, password, false).await?;
                } else {
                    for entry in dav_items(propfind(client, root, user, password, 1).await?).await?
                    {
                        if entry.is_dir() {
                            if let Some(name) = direct_child(root, &entry.href) {
                                names.push(name)
                            }
                        }
                    }
                }
                format!("/{}", segments(path)?.join("/"))
            }
            Self::Ssh { files, dir, .. } => {
                let current = if dir.is_empty() {
                    "/".to_owned()
                } else {
                    dir.clone()
                };
                if let Some(n) = new {
                    let child = format!("{dir}/{n}");
                    if files.try_exists(child.clone()).await.map_err(network)? {
                        return Err(duplicate());
                    }
                    files.create_dir(child).await.map_err(network)?;
                } else {
                    for entry in files.read_dir(current.clone()).await.map_err(network)? {
                        if entry.metadata().is_dir() {
                            {
                                let name = entry.file_name();
                                if name_ok(&name) {
                                    names.push(name)
                                }
                            }
                        }
                    }
                }
                current
            }
        };
        names.sort();
        names.dedup();
        let path = new
            .map(|name| format!("{}/{name}", current.trim_end_matches('/')))
            .unwrap_or(current);
        Ok(json!({"path":path,"folders":names,"created":new.is_some()}))
    }
    pub(crate) async fn remove_backup(&self, name: &str) -> Result<()> {
        match self {
            Self::Drive(d) => d.remove(name).await?,
            Self::Dav {
                client,
                root,
                user,
                password,
            } => {
                let response = client
                    .delete(root.join(name).map_err(network)?)
                    .basic_auth(user, Some(password))
                    .send()
                    .await
                    .map_err(network)?;
                if !response.status().is_success() && response.status() != StatusCode::NOT_FOUND {
                    return Err(status(response.status()));
                }
            }
            Self::Ssh { files, dir, .. } => {
                let path = format!("{dir}/{name}");
                if files.try_exists(path.clone()).await.map_err(network)? {
                    files.remove_file(path).await.map_err(network)?;
                }
            }
        }
        Ok(())
    }
}

#[test]
fn dav_child_paths_are_scoped() {
    let root = Url::parse("https://example.org/dav/").unwrap();
    let url = child(&root, "中文 & #1%").unwrap();
    assert_eq!(
        direct_child(&root, url.as_str()).as_deref(),
        Some("中文 & #1%")
    );
    for bad in [
        "/dav/",
        "/dav/a/b",
        "/dav2/a",
        "https://other.example/dav/a",
        "/dav/%2E%2E",
        "/dav/a%2fb",
    ] {
        assert_eq!(direct_child(&root, bad), None);
    }
    for bad in ["../a", "a/./b", "http://invalid", "a\\b", "a/\0"] {
        assert!(segments(bad).is_err());
    }
}
