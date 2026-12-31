//! Graph drive items are resolved relative to the authorized app folder only.
use super::super::onedrive_auth::{client, parse, read, DRIVE};
use super::*;
use reqwest::Response;

#[derive(Clone)]
pub(in crate::service) struct Drive {
    client: Client,
    token: String,
    root: Url,
    folder: Vec<String>,
}
fn status(code: StatusCode) -> ApiError {
    match code.as_u16() {
        401 | 403 => error("sync_auth", "OneDrive 授权已失效或没有应用文件夹权限"),
        409 | 412 => error("sync_race", "OneDrive 文件已存在，请重新检查同步"),
        429 => error("sync_rate", "OneDrive 请求过于频繁，请稍后再试"),
        _ => error(
            "sync_network",
            format!("OneDrive 返回 HTTP {}", code.as_u16()),
        ),
    }
}
fn checked(response: Response) -> Result<Response> {
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(status(response.status()))
    }
}
fn valid(s: &str) -> bool {
    !s.is_empty()
        && !matches!(s, "." | "..")
        && !s.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !s.chars().any(char::is_control)
}
impl Drive {
    pub(super) fn new(root_id: &str, token: String) -> Result<Self> {
        if !valid(root_id) || token.trim().is_empty() {
            return Err(bad_target());
        }
        let mut root = Url::parse(DRIVE).map_err(network)?;
        root.path_segments_mut()
            .map_err(|_| bad_target())?
            .push("items")
            .push(root_id);
        Ok(Self {
            client: client()?,
            token,
            root,
            folder: vec![],
        })
    }
    fn item(&self, path: &str, action: &str) -> Result<Url> {
        let mut url = self.root.clone();
        let mut parts = self
            .folder
            .iter()
            .map(String::as_str)
            .chain(directories::segments(path)?)
            .peekable();
        if parts.peek().is_some() {
            let mut encoded = String::new();
            for part in parts {
                if !valid(part) {
                    return Err(bad_target());
                }
                let mut p = self.root.clone();
                p.set_path("");
                p.path_segments_mut().map_err(|_| bad_target())?.push(part);
                encoded.push_str(p.path());
            }
            url = Url::parse(&format!(
                "{url}:{encoded}{}",
                if action.is_empty() { "" } else { ":" }
            ))
            .map_err(network)?;
        }
        if !action.is_empty() {
            url.path_segments_mut()
                .map_err(|_| bad_target())?
                .push(action);
        }
        Ok(url)
    }
    fn request(&self, method: Method, url: Url) -> Result<reqwest::RequestBuilder> {
        if url.origin() != self.root.origin()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(bad_target());
        }
        Ok(self.client.request(method, url).bearer_auth(&self.token))
    }
    async fn metadata(&self, name: &str) -> Result<Option<Value>> {
        let r = self
            .request(Method::GET, self.item(name, "")?)?
            .send()
            .await
            .map_err(network)?;
        if r.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        Ok(Some(parse(checked(r)?).await?))
    }
    pub(super) async fn modified_ms(&self, name: &str) -> Option<i64> {
        let v = self.metadata(name).await.ok()??;
        chrono::DateTime::parse_from_rfc3339(v["lastModifiedDateTime"].as_str()?)
            .ok()
            .map(|v| v.timestamp_millis())
    }
    pub(super) async fn folder(&mut self, location: Location<'_>) -> Result<String> {
        let (path, create) = location.spec();
        for seg in directories::segments(path)? {
            if !valid(seg) {
                return Err(bad_target());
            }
            if create {
                match self.metadata(seg).await? {
                    Some(v) if v["folder"].is_object() => {}
                    Some(_) => return Err(directories::duplicate()),
                    None => self.mkdir(seg, true).await?,
                }
            }
            self.folder.push(seg.into());
        }
        if !create
            && matches!(location, Location::Sync(_) | Location::Backup(_))
            && !self
                .metadata("")
                .await?
                .is_some_and(|v| v["folder"].is_object())
        {
            return Err(error(
                "missing_directory",
                "OneDrive 目录不存在，请先浏览并新建目录",
            ));
        }
        Ok(self.folder.join("/"))
    }
    pub(super) async fn mkdir(&self, name: &str, allow: bool) -> Result<()> {
        if !valid(name) {
            return Err(bad_target());
        }
        let r = self
            .request(Method::POST, self.item("", "children")?)?
            .header("Content-Type", "application/json")
            .body(
                json!({"name":name,"folder":{},"@microsoft.graph.conflictBehavior":"fail"})
                    .to_string(),
            )
            .send()
            .await
            .map_err(network)?;
        if r.status() == StatusCode::CONFLICT {
            if allow
                && self
                    .metadata(name)
                    .await?
                    .is_some_and(|v| v["folder"].is_object())
            {
                return Ok(());
            }
            return Err(directories::duplicate());
        }
        checked(r)?;
        Ok(())
    }
    pub(super) async fn list(&self) -> Result<Vec<String>> {
        let mut url = self.item("", "children")?;
        url.query_pairs_mut()
            .append_pair("$select", "name,folder")
            .append_pair("$top", "200");
        let mut names = Vec::new();
        for _ in 0..128 {
            let res = self
                .request(Method::GET, url)?
                .send()
                .await
                .map_err(network)?;
            let page = parse(checked(res)?).await?;
            for v in page["value"].as_array().ok_or_else(bad_target)? {
                if v["folder"].is_object() {
                    if let Some(n) = v["name"].as_str().filter(|n| valid(n)) {
                        names.push(n.to_string())
                    }
                }
            }
            let Some(next) = page["@odata.nextLink"].as_str() else {
                return Ok(names);
            };
            url = Url::parse(next).map_err(network)?;
        }
        Err(error("directory_size", "该目录项目过多，请直接粘贴路径"))
    }
    pub(super) async fn get(&self, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        let mut r = self
            .request(Method::GET, self.item(name, "content")?)?
            .send()
            .await
            .map_err(network)?;
        if r.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        // /content issues a short-lived, preauthenticated download URL. Never
        // forward our Microsoft bearer token on the second request.
        if r.status() == StatusCode::FOUND {
            let link = r
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|h| h.to_str().ok())
                .ok_or_else(bad_target)?;
            let dest = Url::parse(link).map_err(network)?;
            if dest.scheme() != "https" || !dest.username().is_empty() || dest.password().is_some()
            {
                return Err(bad_target());
            }
            r = self.client.get(dest).send().await.map_err(network)?;
        }
        if r.status() != StatusCode::OK {
            return Err(status(r.status()));
        }
        Ok(Some(read(r, limit).await?))
    }
    pub(super) async fn publish(&self, name: &str, data: Vec<u8>) -> Result<()> {
        if data.len() > 250_000_000 {
            return Err(error("sync_size", "备份超过 OneDrive 单次上传上限"));
        }
        let mut url = self.item(name, "content")?;
        url.query_pairs_mut()
            .append_pair("@microsoft.graph.conflictBehavior", "fail");
        let r = self
            .request(Method::PUT, url)?
            .header("If-None-Match", "*")
            .header("Content-Type", "application/octet-stream")
            .body(data)
            .send()
            .await
            .map_err(network)?;
        checked(r)?;
        Ok(())
    }
    pub(super) async fn remove(&self, name: &str) -> Result<()> {
        let r = self
            .request(Method::DELETE, self.item(name, "")?)?
            .send()
            .await
            .map_err(network)?;
        if r.status() != StatusCode::NOT_FOUND {
            checked(r)?;
        }
        Ok(())
    }
}
#[test]
fn graph_paths_and_paging_stay_scoped() {
    let d = Drive::new("abc!123", "dummy".into()).unwrap();
    assert_eq!(
        d.item("", "children").unwrap().as_str(),
        "https://graph.microsoft.com/v1.0/me/drive/items/abc!123/children"
    );
    assert_eq!(
        d.item("a b/#1%.mp3", "content").unwrap().as_str(),
        "https://graph.microsoft.com/v1.0/me/drive/items/abc!123:/a%20b/%231%25.mp3:/content"
    );
    assert!(d.item("../x", "").is_err());
    assert!(d
        .request(
            Method::GET,
            Url::parse("https://other.example/next").unwrap()
        )
        .is_err());
}

#[test]
fn graph_folder_pagination_publish_and_download() {
    use std::io::{BufRead, BufReader, Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let root = format!("http://{}/items/test", server.local_addr().unwrap());
    let page = format!(
        r#"{{"value":[{{"name":"a","folder":{{}}}}],"@odata.nextLink":"{root}/children?next=1"}}"#
    );
    let fixture = std::thread::spawn(move || {
        for (method, path, code, body) in [
            ("GET", "/items/test/children?", 200, page.as_str()),
            (
                "GET",
                "/items/test/children?next=1",
                200,
                r#"{"value":[{"name":"b","folder":{}},{"name":"skip.mp3","file":{}}]}"#,
            ),
            ("POST", "/items/test/children", 201, "{}"),
            ("GET", "/items/test:/save ", 200, r#"{"folder":{}}"#),
            ("PUT", "/items/test:/save/log:/content?", 201, "{}"),
            ("PUT", "/items/test:/save/log:/content?", 409, "{}"),
            ("GET", "/items/test:/save/part:/content ", 404, "{}"),
            (
                "GET",
                "/items/test:/save/audio/abc.mp3:/content ",
                200,
                "abc",
            ),
            ("DELETE", "/items/test:/save/backup ", 204, ""),
        ] {
            let (mut s, _) = server.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
            let mut input = BufReader::new(&mut s);
            let mut line = String::new();
            input.read_line(&mut line).unwrap();
            assert!(line.starts_with(&format!("{method} {path}")), "{line}");
            if method == "PUT" {
                assert!(line.contains("conflictBehavior=fail"));
            }
            let mut auth = false;
            let mut bytes = 0;
            loop {
                line.clear();
                assert!(input.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if line.eq_ignore_ascii_case("authorization: Bearer dummy\r\n") {
                    auth = true;
                }
                if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
                    bytes = n.trim().parse().unwrap()
                }
            }
            assert!(auth);
            let mut data = vec![0; bytes];
            input.read_exact(&mut data).unwrap();
            if method == "PUT" {
                assert_eq!(data, b"hello")
            }
            if method == "POST" {
                assert_eq!(
                    serde_json::from_slice::<Value>(&data).unwrap()["name"],
                    "save"
                )
            }
            write!(
                s,
                "HTTP/1.1 {code} response\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    cloud::run(15, async {
        let mut d = Drive::new("test", "dummy".into())?;
        d.root = Url::parse(&root).unwrap();
        assert_eq!(d.list().await?, ["a", "b"]);
        d.mkdir("save", false).await?;
        assert_eq!(d.folder(Location::Sync("save")).await?, "save");
        d.publish("log", b"hello".to_vec()).await?;
        assert_eq!(
            d.publish("log", b"hello".to_vec()).await.unwrap_err().code,
            "sync_race"
        );
        assert!(d.get("part", 100).await?.is_none());
        assert_eq!(d.get("audio/abc.mp3", 3).await?.unwrap(), b"abc");
        d.remove("backup").await?;
        Ok(json!({}))
    })
    .unwrap();
    fixture.join().unwrap();
}
