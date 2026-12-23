//! Runs the script named by `OBX_SCRIPT` in the page and prints what it reports.
use tauri::webview::PageLoadEvent;
use tauri::{Builder, Wry};

/// Output of the script. A message with `exit` ends the app with this code.
#[tauri::command]
pub fn automation(text: String, exit: Option<i32>) {
    println!("{text}");
    if let Some(code) = exit {
        std::process::exit(code);
    }
}

/// Like a click on the close button of the window.
#[tauri::command]
pub fn automation_close(window: tauri::WebviewWindow) {
    let _ = window.close();
}

pub fn attach(builder: Builder<Wry>) -> Builder<Wry> {
    builder.on_page_load(|webview, load| {
        if load.event() == PageLoadEvent::Finished {
            let path = std::env::var_os("OBX_SCRIPT").expect("OBX_SCRIPT names the script");
            let script = std::fs::read_to_string(path).expect("the script is readable");
            webview.eval(script).expect("the script starts");
        }
    })
}
