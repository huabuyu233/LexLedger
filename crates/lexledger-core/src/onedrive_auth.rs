//! Microsoft public client, device authorization flow. No application secret.
//! These replies are for the native credential stores only.
use super::*;
use reqwest::{Client, StatusCode};
use std::time::Duration;

const SCOPE: &str = "https://graph.microsoft.com/Files.ReadWrite.AppFolder offline_access";
const LOGIN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
// Public registration shared by Windows and Android. Forks can supply their own
// client ID at build time. Device authorization never uses a client secret.
const LEXLEDGER_CLIENT_ID: &str = "02593379-a9b0-478d-8dfd-9b44119b3aa6";
pub(super) const DRIVE: &str = "https://graph.microsoft.com/v1.0/me/drive";
fn client_id() -> Result<&'static str> {
    let id = option_env!("LEXLEDGER_ONEDRIVE_CLIENT_ID")
        .unwrap_or(LEXLEDGER_CLIENT_ID)
        .trim();
    if !Uuid::parse_str(id).is_ok_and(|id| !id.is_nil()) {
        return Err(error(
            "onedrive_config",
            "此版本未配置 OneDrive 应用 ID，请联系发布者。",
        ));
    }
    Ok(id)
}
fn auth() -> ApiError {
    error("onedrive_auth", "OneDrive 授权已失效，请重新登录")
}
fn network<E>(_: E) -> ApiError {
    error("onedrive_network", "无法连接微软服务，请检查网络后重试")
}
fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().filter(|s| !s.is_empty()).ok_or_else(auth)
}
pub(super) fn client() -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(45))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(network)
}
pub(super) async fn read(mut r: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(network)? {
        if bytes.len() + chunk.len() > limit {
            return Err(error("sync_size", "OneDrive 文件超过大小限制"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
pub(super) async fn parse(r: reqwest::Response) -> Result<Value> {
    serde_json::from_slice(&read(r, 8 * 1024 * 1024).await?).map_err(network)
}
async fn form(client: &Client, endpoint: &str, params: &[(&str, &str)]) -> Result<Value> {
    let r = client
        .post(format!("{LOGIN}/{endpoint}"))
        .form(params)
        .send()
        .await
        .map_err(network)?;
    if !matches!(r.status(), StatusCode::BAD_REQUEST | StatusCode::OK) {
        return Err(network(()));
    }
    let v = parse(r).await?;
    match v["error"].as_str() {
        None => Ok(v),
        Some("authorization_pending") => Ok(json!({"status":"pending"})),
        Some("slow_down") => Ok(json!({"status":"slow_down"})),
        Some("invalid_client" | "unauthorized_client" | "invalid_scope") => {
            Err(error("onedrive_config", "请检查 OneDrive 应用注册和权限"))
        }
        _ => Err(auth()),
    }
}

pub fn start() -> Result<Value> {
    let id = client_id()?;
    cloud::run(24, async move {
        let r = form(
            &client()?,
            "devicecode",
            &[("client_id", id), ("scope", SCOPE)],
        )
        .await?;
        Ok(
            json!({"userCode":field(&r,"user_code")?,"ticket":field(&r,"device_code")?,
            "expiresIn":r["expires_in"].as_u64().unwrap_or(900).min(1800),
            "interval":r["interval"].as_u64().unwrap_or(5).clamp(1,120)}),
        )
    })
}

pub fn poll(ticket: String) -> Result<Value> {
    let id = client_id()?;
    cloud::run(35, async move {
        let c = client()?;
        let r = form(
            &c,
            "token",
            &[
                ("client_id", id),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", &ticket),
            ],
        )
        .await?;
        if matches!(r["status"].as_str(), Some("pending" | "slow_down")) {
            return Ok(r);
        }
        let root = c
            .get(format!("{DRIVE}/special/approot"))
            .bearer_auth(field(&r, "access_token")?)
            .send()
            .await
            .map_err(network)?;
        if !root.status().is_success() {
            return Err(error(
                "onedrive_folder",
                "请确认已启用 OneDrive 并授权读写应用文件夹",
            ));
        }
        let folder = parse(root).await?;
        let root_id = field(&folder, "id")?;
        Ok(json!({"status":"ready","target":credentials(id,root_id,&r,None)?}))
    })
}

fn credentials(id: &str, root: &str, r: &Value, previous: Option<&str>) -> Result<Value> {
    let life = r["expires_in"]
        .as_i64()
        .filter(|n| *n > 0 && *n <= 86400)
        .ok_or_else(auth)?;
    let refresh = r["refresh_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or(previous)
        .ok_or_else(auth)?;
    Ok(
        json!({"type":"onedrive","clientId":id,"rootId":root,"accessToken":field(r,"access_token")?,
        "refreshToken":refresh,"expiresAt":now()+1000*life}),
    )
}

// Called by native clients before using an expiring grant. Replace the complete
// encrypted target in one write. Folder identity is stable across rotations.
pub fn refresh(target: Value) -> Result<Value> {
    let id = client_id()?;
    if target["type"] != "onedrive" || target["clientId"] != id {
        return Err(auth());
    }
    if target["expiresAt"].as_i64().unwrap_or(0) > now() + 120_000 {
        return Ok(json!({}));
    }
    cloud::run(12, async move {
        let old = field(&target, "refreshToken")?;
        let r = form(
            &client()?,
            "token",
            &[
                ("client_id", id),
                ("grant_type", "refresh_token"),
                ("refresh_token", old),
                ("scope", SCOPE),
            ],
        )
        .await?;
        Ok(json!({"target":credentials(id,field(&target,"rootId")?,&r,Some(old))?}))
    })
}

#[test]
fn rotates_tokens_without_changing_folder() {
    let next = credentials(
        "client",
        "folder",
        &json!({"expires_in":3600,"access_token":"new","refresh_token":"next"}),
        Some("previous"),
    )
    .unwrap();
    assert_eq!(next["refreshToken"], "next");
    assert_eq!(next["rootId"], "folder");
    assert!(next["expiresAt"].as_i64().unwrap() > now());
    assert!(credentials(
        "client",
        "folder",
        &json!({"access_token":"new","expires_in":3600}),
        None
    )
    .is_err());
}
