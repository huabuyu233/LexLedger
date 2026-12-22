#![windows_subsystem = "windows"]
mod store;
use std::sync::Mutex;
use store::Library;
use tauri::{Manager, State};

#[tauri::command]
fn read_library(db: State<'_, Mutex<Library>>) -> Result<(i64, Vec<(String, String)>), String> {
    db.lock()
        .map_err(|e| e.to_string())?
        .read()
        .map_err(|e| e.to_string())
}
#[tauri::command]
fn save_library(
    db: State<'_, Mutex<Library>>,
    revision: i64,
    batch: Vec<(String, String)>,
) -> Result<i64, String> {
    db.lock()
        .map_err(|e| e.to_string())?
        .commit(revision, batch)
}
fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let exe = std::env::current_exe()?;
            let folder = exe.parent().expect("App directory");
            let portable = folder.join("portable.flag").is_file();
            let dir = if portable {
                folder.join("data")
            } else {
                app.path().app_data_dir()?
            };
            std::fs::create_dir_all(&dir)?;
            app.manage(Mutex::new(Library::open(&dir.join("user_data.db"))?));
            let mut builder =
                tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?;
            if portable {
                builder = builder.data_directory(dir.join("WebView2"));
            }
            builder.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![read_library, save_library])
        .run(tauri::generate_context!())
        .expect("Unable to run LexLedger");
}
