//! The desktop app: one window and one bridge to the commands.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ds_app::{App, FileProblem, Folders, Problem};
use serde_json::Value;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use tauri::{Emitter, Manager, State, WebviewWindow, Window, WindowEvent, Wry};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

/// Runs a command of the app outside of the thread of the window.
#[tauri::command]
async fn call(app: State<'_, Arc<App>>, name: String, input: Value) -> Result<Value, Problem> {
    let app = Arc::clone(&app);
    tauri::async_runtime::spawn_blocking(move || app.call(&name, input))
        .await
        .unwrap_or(Err(Problem::Internal))
}

/// The place of a chosen file. The interface needs it as text, and a few systems allow names that are not text.
fn place(file: FilePath) -> Result<String, Problem> {
    let unreadable = Problem::File {
        why: FileProblem::Unreadable,
    };
    let path = file.into_path().map_err(|_| unreadable)?;
    path.into_os_string().into_string().map_err(|_| unreadable)
}

/// A window of the system that belongs to the window of the app, so it cannot go behind it.
fn dialog(window: &WebviewWindow) -> FileDialogBuilder<Wry> {
    window.dialog().file().set_parent(window)
}

/// Asks the person for files with data. The list is empty when they close the window.
#[tauri::command]
async fn choose_files(window: WebviewWindow) -> Result<Vec<String>, Problem> {
    let choose = move || dialog(&window).blocking_pick_files();
    let files = tauri::async_runtime::spawn_blocking(choose)
        .await
        .map_err(|_| Problem::Internal)?;
    files.into_iter().flatten().map(place).collect()
}

/// Asks the person for one folder with files.
#[tauri::command]
async fn choose_folder(window: WebviewWindow) -> Result<Option<String>, Problem> {
    let choose = move || dialog(&window).blocking_pick_folder();
    let folder = tauri::async_runtime::spawn_blocking(choose)
        .await
        .map_err(|_| Problem::Internal)?;
    folder.map(place).transpose()
}

/// Asks the person for one file with a recipe.
#[tauri::command]
async fn choose_recipe(window: WebviewWindow) -> Result<Option<String>, Problem> {
    let choose = move || dialog(&window).blocking_pick_file();
    let file = tauri::async_runtime::spawn_blocking(choose)
        .await
        .map_err(|_| Problem::Internal)?;
    file.map(place).transpose()
}

/// Asks the person where a file goes. The window starts at a place that is already known.
#[tauri::command]
async fn choose_destination(
    window: WebviewWindow,
    place: PathBuf,
) -> Result<Option<String>, Problem> {
    let choose = move || {
        let mut dialog = dialog(&window);
        if let Some(folder) = place.parent().filter(|folder| folder.is_dir()) {
            dialog = dialog.set_directory(folder);
        }
        if let Some(name) = place.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        dialog.blocking_save_file()
    };
    let file = tauri::async_runtime::spawn_blocking(choose)
        .await
        .map_err(|_| Problem::Internal)?;
    file.map(self::place).transpose()
}

/// Closes the window, also when a run saves. The run stops first, so it cleans what it began.
#[tauri::command]
async fn leave(app: State<'_, Arc<App>>, window: WebviewWindow) -> Result<(), Problem> {
    let app = Arc::clone(&app);
    let close = move || app.close();
    // The person decided to leave, so a problem here does not keep the window open.
    let _ = tauri::async_runtime::spawn_blocking(close).await;
    window.destroy().map_err(|_| Problem::Internal)
}

/// A window that closes would stop a run without a word, so the interface asks the person first.
fn hear(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && window.state::<Arc<App>>().is_saving()
        && window.emit("leave", ()).is_ok()
    {
        api.prevent_close();
    }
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
        .on_window_event(hear)
        .invoke_handler(tauri::generate_handler![
            call,
            choose_files,
            choose_folder,
            choose_recipe,
            choose_destination,
            leave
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
