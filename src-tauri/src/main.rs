// Without this, Windows opens a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(feature = "automation")]
mod automation;
mod menu;
#[cfg(target_os = "macos")]
mod terminate;

use obx_app::{App, Error};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;
use tauri::ipc::{Channel, Response};
use tauri::path::BaseDirectory;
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
fn open_releases(app: AppHandle) -> Result<(), Error> {
    let page = format!("{REPOSITORY}/releases/latest");
    app.opener().open_url(page, None::<&str>).map_err(failed)
}

#[tauri::command]
fn open_library_page(app: AppHandle) -> Result<(), Error> {
    let page = "https://github.com/objectbox/objectbox-c/releases";
    app.opener().open_url(page, None::<&str>).map_err(failed)
}

/// Opens the licenses of the libraries in the text editor of the system.
#[tauri::command]
fn open_licenses(app: AppHandle) -> Result<(), Error> {
    let path = app.path().resolve("THIRD_PARTY_LICENSES.txt", BaseDirectory::Resource);
    let path = path.map_err(failed)?.to_string_lossy().into_owned();
    app.opener().open_path(path, None::<&str>).map_err(failed)
}

/// How often the page was asked about quitting, and the last question that it answered.
static ASKED: AtomicUsize = AtomicUsize::new(0);
static ANSWERED: AtomicUsize = AtomicUsize::new(0);

/// Whether the page has changes. It can be late by a few milliseconds, so it is only used where
/// the system wants an answer at once.
static UNSAVED: AtomicBool = AtomicBool::new(false);

#[tauri::command]
fn set_unsaved(unsaved: bool) {
    UNSAVED.store(unsaved, Relaxed);
}

/// Lets the page decide, because only it knows for sure whether changes would be lost. A flag on
/// this side would be late if the window is closed right after a change.
fn ask_to_quit(app: &AppHandle) {
    let question = ASKED.fetch_add(1, Relaxed) + 1;
    let _ = app.emit("quit", ());
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        // A page that hangs must not keep the app open for ever.
        if ANSWERED.load(Relaxed) < question {
            app.exit(0);
        }
    });
}

/// The answer of the page: quit now, or stay because it asks the user.
#[tauri::command]
fn quit(app: AppHandle, now: bool) {
    ANSWERED.store(ASKED.load(Relaxed), Relaxed);
    if now {
        UNSAVED.store(false, Relaxed);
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
            let library = paths.resolve("objectbox", BaseDirectory::Resource)?;
            let logic = App::new(&paths.app_data_dir()?, &paths.app_cache_dir()?, &library)?;
            app.manage(Arc::new(logic));
            menu::attach(app);
            #[cfg(target_os = "macos")]
            terminate::attach(app.handle());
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
            open_releases,
            open_library_page,
            open_licenses,
            quit,
            set_unsaved,
            launch_file,
            system_language,
            menu::set_menu,
            #[cfg(feature = "automation")]
            automation::automation,
            #[cfg(feature = "automation")]
            automation::automation_close,
            #[cfg(all(feature = "automation", target_os = "macos"))]
            automation::automation_terminate
        ])
        .build(tauri::generate_context!())
        .expect("the app could not start");
    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            handle.state::<Arc<App>>().close_all();
        }
    });
}
