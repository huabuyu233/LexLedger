#![windows_subsystem = "windows"]
mod data_location;
mod store;
use data_location::DataLocation;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

#[tauri::command]
fn read_library(
    db: State<'_, Mutex<DataLocation>>,
) -> Result<(i64, Vec<(String, String)>), String> {
    db.lock()
        .map_err(|e| e.to_string())?
        .library
        .read()
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn save_library(
    db: State<'_, Mutex<DataLocation>>,
    revision: i64,
    batch: Vec<(String, String)>,
) -> Result<i64, String> {
    db.lock()
        .map_err(|e| e.to_string())?
        .library
        .commit(revision, batch)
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
            read_library,
            save_library,
            data_directory,
            pick_data_directory,
            change_data_directory
        ])
        .run(tauri::generate_context!())
        .expect("Unable to run LexLedger");
}
