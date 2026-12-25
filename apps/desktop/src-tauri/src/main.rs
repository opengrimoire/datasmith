//! The desktop app: one window and one bridge to the commands.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ds_app::{App, Folders, Problem};
use serde_json::Value;
use std::process::ExitCode;
use std::sync::Arc;
use tauri::{Manager, State};

/// Runs a command of the app outside of the thread of the window.
#[tauri::command]
async fn call(app: State<'_, Arc<App>>, name: String, input: Value) -> Result<Value, Problem> {
    let app = Arc::clone(&app);
    tauri::async_runtime::spawn_blocking(move || app.call(&name, input))
        .await
        .unwrap_or(Err(Problem::Internal))
}

fn main() -> ExitCode {
    let result = tauri::Builder::default()
        .setup(|app| {
            let folders = Folders {
                data: app.path().app_data_dir()?,
                cache: app.path().app_cache_dir()?,
            };
            app.manage(Arc::new(App::new(folders)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!());
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("The window could not open: {error}");
            ExitCode::FAILURE
        }
    }
}
