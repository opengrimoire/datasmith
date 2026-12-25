//! The desktop app: one window and one bridge to the commands.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ds_app::{App, Folders, Problem};
use serde_json::Value;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

/// Runs a command of the app outside of the thread of the window.
#[tauri::command]
async fn call(app: State<'_, Arc<App>>, name: String, input: Value) -> Result<Value, Problem> {
    let app = Arc::clone(&app);
    tauri::async_runtime::spawn_blocking(move || app.call(&name, input))
        .await
        .unwrap_or(Err(Problem::Internal))
}

/// The place of a chosen file.
fn place(file: FilePath) -> Option<String> {
    let path = file.into_path().ok()?;
    path.into_os_string().into_string().ok()
}

/// Asks the person for files with data. The list is empty when they close the window.
#[tauri::command]
async fn choose_files(app: AppHandle) -> Result<Vec<String>, Problem> {
    let choose = move || app.dialog().file().blocking_pick_files();
    let files = tauri::async_runtime::spawn_blocking(choose)
        .await
        .map_err(|_| Problem::Internal)?;
    Ok(files.into_iter().flatten().filter_map(place).collect())
}

/// Asks the person for one file with a recipe.
#[tauri::command]
async fn choose_recipe(app: AppHandle) -> Result<Option<String>, Problem> {
    let choose = move || app.dialog().file().blocking_pick_file();
    let file = tauri::async_runtime::spawn_blocking(choose)
        .await
        .map_err(|_| Problem::Internal)?;
    Ok(file.and_then(place))
}

/// Asks the person where a file goes. The window starts at a place that is already known.
#[tauri::command]
async fn choose_destination(app: AppHandle, place: PathBuf) -> Result<Option<String>, Problem> {
    let choose = move || {
        let mut window = app.dialog().file();
        if let Some(folder) = place.parent().filter(|folder| folder.is_dir()) {
            window = window.set_directory(folder);
        }
        if let Some(name) = place.file_name() {
            window = window.set_file_name(name.to_string_lossy());
        }
        window.blocking_save_file()
    };
    let file = tauri::async_runtime::spawn_blocking(choose)
        .await
        .map_err(|_| Problem::Internal)?;
    Ok(file.and_then(self::place))
}

fn main() -> ExitCode {
    ds_app::hide_messages();
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let folders = Folders {
                data: app.path().app_data_dir()?,
                cache: app.path().app_cache_dir()?,
                documents: app
                    .path()
                    .document_dir()
                    .or_else(|_| app.path().home_dir())?,
            };
            app.manage(Arc::new(App::new(folders)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            call,
            choose_files,
            choose_recipe,
            choose_destination
        ])
        .run(tauri::generate_context!());
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("The window could not open: {error}");
            ExitCode::FAILURE
        }
    }
}
