#![windows_subsystem = "windows"]
mod data_location;
mod device_sync;
use data_location::DataLocation;
use lexledger_core::service::Request;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

#[tauri::command]
async fn core_call(app: AppHandle, request: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let db = app.state::<Mutex<DataLocation>>();
        Ok(lexledger_core::service::Core::shared_json(
            db.inner(),
            &request,
        ))
    })
    .await
    .map_err(|_| "后台任务失败")?
}

// The WebView can only request an indexed word, never a path or byte range.
#[tauri::command]
async fn pronunciation_clip(
    app: AppHandle,
    book_id: String,
    word_id: String,
    owner: String,
    sealed: Vec<u8>,
    directory: String,
) -> Result<tauri::ipc::Response, String> {
    let params =
        serde_json::json!({"bookId":book_id,"wordId":word_id,"owner":owner,"directory":directory});
    let raw = device_sync::saved_server_call(app, sealed, "pronunciation".into(), params).await?;
    let response: serde_json::Value = serde_json::from_str(&raw).map_err(|_| "无法解析发音结果")?;
    let bytes = match response["result"]["path"].as_str() {
        Some(path) => std::fs::read(path).map_err(|_| "发音缓存不可用")?,
        None => vec![],
    };
    Ok(tauri::ipc::Response::new(bytes))
}

// Binary upload keeps a large APKG out of a JSON array of numbers.
#[tauri::command]
async fn prepare_file(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<serde_json::Value, String> {
    let extension = request
        .headers()
        .get("x-lexledger-extension")
        .and_then(|v| v.to_str().ok())
        .ok_or("未提供文件格式")?
        .to_owned();
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("无法读取文件".into());
    };
    let content = bytes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = app.state::<Mutex<DataLocation>>();
        let mut location = db.lock().map_err(|_| "学习数据暂不可用")?;
        location
            .core
            .call(Request::PrepareFile {
                name: format!("import.{extension}"),
                content,
            })
            .map_err(|e| e.message)
    })
    .await
    .map_err(|_| "导入失败")?
}

#[tauri::command]
fn data_directory(db: State<'_, Mutex<DataLocation>>) -> Result<String, String> {
    Ok(db
        .lock()
        .map_err(|e| e.to_string())?
        .dir
        .to_string_lossy()
        .into_owned())
}

#[tauri::command]
async fn pick_data_directory(app: AppHandle) -> Result<Option<String>, String> {
    let path = app
        .dialog()
        .file()
        .set_title("选择学习数据目录")
        .blocking_pick_folder();
    path.map(|file| {
        file.into_path()
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| e.to_string())
    })
    .transpose()
}

#[tauri::command]
async fn change_data_directory(
    db: State<'_, Mutex<DataLocation>>,
    directory: String,
    existing: bool,
) -> Result<(), String> {
    db.lock()
        .map_err(|e| e.to_string())?
        .change(PathBuf::from(directory), existing)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let exe = std::env::current_exe()?;
            let folder = exe.parent().expect("App directory");
            let portable = folder.join("portable.flag").is_file();
            let (dir, pointer, legacy) = if portable {
                (folder.join("data"), folder.join("data-location.json"), None)
            } else {
                let local = app.path().app_local_data_dir()?;
                (
                    local.clone(),
                    local.join("data-location.json"),
                    Some(app.path().app_data_dir()?),
                )
            };
            let location = match DataLocation::open(dir.clone(), pointer, legacy) {
                Ok(location) => location,
                Err(error) => {
                    let handle = app.handle().clone();
                    app.dialog()
                        .message(format!(
                            "无法读取学习数据。请确认数据目录可用，然后重新打开单词簿。\n\n{error}"
                        ))
                        .title("单词簿 · 数据目录")
                        .kind(MessageDialogKind::Error)
                        .show(move |_| handle.exit(1));
                    return Ok(());
                }
            };
            app.manage(Mutex::new(location));
            let mut builder =
                tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?;
            if portable {
                builder = builder.data_directory(dir.join("WebView2"));
            }
            builder.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            core_call,
            pronunciation_clip,
            device_sync::protect_sync_target,
            device_sync::onedrive_start,
            device_sync::onedrive_poll,
            device_sync::onedrive_refresh,
            device_sync::onedrive_browser,
            device_sync::saved_server_call,
            prepare_file,
            data_directory,
            pick_data_directory,
            change_data_directory
        ])
        .run(tauri::generate_context!())
        .expect("Unable to run LexLedger");
}
