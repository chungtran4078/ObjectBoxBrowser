// Without this, Windows opens a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(feature = "automation")]
mod automation;
mod menu;

use obx_app::{App, Error};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;

const REPOSITORY: &str = "https://github.com/chungtran4078/ObjectBoxBrowser";

fn failed(error: impl ToString) -> Error {
    Error::new(error.to_string())
}

/// Every request of the interface, see `Request` in `obx-app`.
#[tauri::command]
async fn request(
    app: State<'_, Arc<App>>,
    body: String,
    events: Channel<Value>,
) -> Result<Response, Error> {
    let app = app.inner().clone();
    let work = move || {
        app.call(&body, &|event| {
            // Fails only if the page is gone, and then nobody waits for the event.
            let _ = events.send(event);
        })
    };
    let answer = tauri::async_runtime::spawn_blocking(work).await.map_err(failed)??;
    // The answer is JSON already.
    Ok(Response::new(answer))
}

#[tauri::command]
fn copy_text(app: AppHandle, text: String) -> Result<(), Error> {
    app.clipboard().write_text(text).map_err(failed)
}

/// Shows a file in Finder or Explorer.
#[tauri::command]
fn reveal(app: AppHandle, path: PathBuf) -> Result<(), Error> {
    app.opener().reveal_item_in_dir(path).map_err(failed)
}

#[tauri::command]
fn open_repository(app: AppHandle) -> Result<(), Error> {
    app.opener().open_url(REPOSITORY, None::<&str>).map_err(failed)
}

#[tauri::command]
fn open_library_page(app: AppHandle) -> Result<(), Error> {
    let page = "https://github.com/objectbox/objectbox-c/releases";
    app.opener().open_url(page, None::<&str>).map_err(failed)
}

/// Whether the page answered the last question about quitting.
static ANSWERED: AtomicBool = AtomicBool::new(false);

/// Lets the page decide, because only it knows for sure whether changes would be lost. A flag on
/// this side would be late if the window is closed right after a change.
fn ask_to_quit(app: &AppHandle) {
    ANSWERED.store(false, Relaxed);
    let _ = app.emit("quit", ());
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        // A page that hangs must not keep the app open for ever.
        if !ANSWERED.load(Relaxed) {
            app.exit(0);
        }
    });
}

/// The answer of the page: quit now, or stay because it asks the user.
#[tauri::command]
fn quit(app: AppHandle, now: bool) {
    ANSWERED.store(true, Relaxed);
    if now {
        app.exit(0);
    }
}

/// The language that the user chose for the system, such as `vi-VN`.
#[tauri::command]
fn system_language() -> Option<String> {
    #[cfg(feature = "automation")]
    if let Ok(language) = std::env::var("OBX_LANGUAGE") {
        return Some(language);
    }
    sys_locale::get_locale()
}

/// The file or folder given on the command line.
#[tauri::command]
fn launch_file() -> Option<PathBuf> {
    let path = std::env::args_os().nth(1).map(PathBuf::from)?;
    path.exists().then_some(path)
}

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(feature = "automation")]
    let builder = automation::attach(builder);
    let app = builder
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let paths = app.path();
            app.manage(Arc::new(App::new(&paths.app_data_dir()?, &paths.app_cache_dir()?)?));
            menu::attach(app);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                ask_to_quit(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            request,
            copy_text,
            reveal,
            open_repository,
            open_library_page,
            quit,
            launch_file,
            system_language,
            menu::set_menu,
            #[cfg(feature = "automation")]
            automation::automation,
            #[cfg(feature = "automation")]
            automation::automation_close
        ])
        .build(tauri::generate_context!())
        .expect("the app could not start");
    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            handle.state::<Arc<App>>().close_all();
        }
    });
}
