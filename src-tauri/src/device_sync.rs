use super::core_call;
use lexledger_core::service::{onedrive_auth, ApiError};
use serde_json::{json, Value};
use tauri::AppHandle;

const ERROR: &str = "无法读取或保存本机同步凭据，请重新配置";

#[cfg(windows)]
fn protect(mut data: Vec<u8>, encrypt: bool) -> Result<Vec<u8>, String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    if data.is_empty() || data.len() > 1024 * 1024 {
        return Err(ERROR.into());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_mut_ptr(),
    };
    let mut context = *b"LexLedger.DeviceSync.v1";
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: context.len() as u32,
        pbData: context.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // SAFETY: both input buffers outlive these synchronous calls. DPAPI owns
    // the result until LocalFree. Use current-user scope and never request UI.
    unsafe {
        let success = if encrypt {
            CryptProtectData(
                &input,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        data.fill(0);
        if success == 0 || output.pbData.is_null() {
            return Err(ERROR.into());
        }
        let bytes = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = bytes.to_vec();
        bytes.fill(0);
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

#[cfg(not(windows))]
fn protect(_: Vec<u8>, _: bool) -> Result<Vec<u8>, String> {
    Err(ERROR.into())
}

#[tauri::command]
pub fn protect_sync_target(target: String) -> Result<Vec<u8>, String> {
    protect(target.into_bytes(), true)
}

// The browser sees the short user code, but never a device or refresh token.
async fn login_work(
    job: impl FnOnce() -> Result<Value, ApiError> + Send + 'static,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|_| ERROR.to_owned())?
        .map_err(|e| e.code.to_owned())
}

#[tauri::command]
pub async fn onedrive_start() -> Result<Value, String> {
    let mut response = login_work(onedrive_auth::start).await?;
    let ticket = json!({"deviceTicket":response["ticket"].take()});
    response["ticket"] = json!(protect(ticket.to_string().into_bytes(), true)?);
    Ok(response)
}

fn unseal(sealed: Vec<u8>) -> Result<Value, String> {
    let mut bytes = protect(sealed, false)?;
    let parsed = serde_json::from_slice(&bytes);
    bytes.fill(0);
    parsed.map_err(|_| ERROR.to_owned())
}

fn seal_reply(mut v: Value) -> Result<Value, String> {
    if let Some(t) = v.as_object_mut().and_then(|r| r.remove("target")) {
        v["sealed"] = json!(protect(t.to_string().into_bytes(), true)?);
    }
    Ok(v)
}

#[tauri::command]
pub async fn onedrive_poll(ticket: Vec<u8>) -> Result<Value, String> {
    let v = unseal(ticket)?;
    let code = v["deviceTicket"].as_str().ok_or(ERROR)?.to_string();
    seal_reply(login_work(move || onedrive_auth::poll(code)).await?)
}

#[tauri::command]
pub async fn onedrive_refresh(sealed: Vec<u8>) -> Result<Value, String> {
    let target = unseal(sealed)?;
    seal_reply(login_work(move || onedrive_auth::refresh(target)).await?)
}

#[tauri::command]
pub fn onedrive_browser() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .arg("https://microsoft.com/devicelogin")
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|_| "browser")?;
        Ok(())
    }
    #[cfg(not(windows))]
    Err("browser".into())
}

// The webview gets the sync result only, never the unsealed password or key.
#[tauri::command]
pub async fn saved_server_call(
    app: AppHandle,
    sealed: Vec<u8>,
    method: String,
    mut params: Value,
) -> Result<String, String> {
    if !matches!(
        method.as_str(),
        "remote_directory" | "sync_check" | "cloud_backup" | "pronunciation"
    ) || !params.is_object()
    {
        return Err(ERROR.into());
    }
    let target = unseal(sealed)?;
    params["target"] = target;
    let request = json!({"apiVersion":1, "method":method, "params":params});
    core_call(app, request.to_string()).await
}

#[cfg(all(test, windows))]
#[test]
fn device_target_roundtrips_and_rejects_damaged_data() {
    let plain = b"offline test data".to_vec();
    let mut sealed = protect(plain.clone(), true).unwrap();
    assert_ne!(sealed, plain);
    assert_eq!(protect(sealed.clone(), false).unwrap(), plain);
    sealed[0] ^= 1;
    assert!(protect(sealed, false).is_err());
}
