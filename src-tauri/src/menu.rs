//! The menu bar. Its entries only name an action, which the page runs. The page also sends the
//! texts, because it knows the language.
use crate::failed;
use obx_app::Error;
use std::collections::HashMap;
use tauri::menu::{CheckMenuItem, Menu, MenuBuilder, MenuItem, SubmenuBuilder};
use tauri::{App, AppHandle, Emitter, Wry};

pub fn attach(app: &App) {
    app.on_menu_event(|app, event| {
        if event.id() == "quit" {
            return crate::ask_to_quit(app);
        }
        let _ = app.emit("menu", event.id().as_ref());
    });
}

/// An action, its text, and whether it is the current choice.
type Choice = (String, String, bool);

/// `choices` has the entries of the submenus in which one entry is checked.
#[tauri::command]
pub fn set_menu(
    app: AppHandle,
    texts: HashMap<String, String>,
    choices: HashMap<String, Vec<Choice>>,
) -> Result<(), Error> {
    let menu = build(&app, &texts, &choices).map_err(failed)?;
    app.set_menu(menu).map_err(failed)?;
    Ok(())
}

fn build(
    app: &AppHandle,
    texts: &HashMap<String, String>,
    choices: &HashMap<String, Vec<Choice>>,
) -> tauri::Result<Menu<Wry>> {
    let text = |id: &str| texts.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let item = |id: &str, key: Option<&str>| {
        MenuItem::with_id(app, id, text(id), true, key.map(|key| format!("CmdOrCtrl+{key}")))
    };
    let about = item("about", None)?;
    let updates = item("updates", None)?;
    let file = SubmenuBuilder::new(app, text("file"))
        .item(&item("open", Some("O"))?)
        .item(&item("scan", None)?)
        .separator()
        .item(&item("new_sql", Some("T"))?)
        .item(&item("reload", Some("R"))?)
        .item(&item("export", Some("E"))?)
        .separator()
        .item(&item("close", Some("W"))?);
    let edit = SubmenuBuilder::new(app, text("edit"))
        .undo_with_text(text("undo"))
        .redo_with_text(text("redo"))
        .separator()
        .cut_with_text(text("cut"))
        .copy_with_text(text("copy"))
        .paste_with_text(text("paste"))
        .select_all_with_text(text("select_all"))
        .build()?;
    let choice = |id: &str| {
        let mut menu = SubmenuBuilder::new(app, text(id));
        for (action, name, checked) in choices.get(id).into_iter().flatten() {
            let entry = CheckMenuItem::with_id(app, action, name, true, *checked, None::<&str>)?;
            menu = menu.item(&entry);
        }
        menu.build()
    };
    let settings = item("settings", Some(","))?;
    // Not the entry of the system, which would end the app without asking about changes.
    let quit = item("quit", Some("Q"))?;
    let history = if cfg!(target_os = "macos") { "Y" } else { "H" };
    let view = SubmenuBuilder::new(app, text("view"))
        .item(&item("palette", Some("K"))?)
        .item(&item("history", Some(history))?)
        .separator()
        .item(&choice("appearance")?)
        .item(&choice("language")?)
        .build()?;
    let help = SubmenuBuilder::new(app, text("help")).item(&item("repository", None)?);

    #[cfg(target_os = "macos")]
    {
        // The first menu carries the name of the app.
        let main = SubmenuBuilder::new(app, "ObjectBox Browser")
            .item(&about)
            .item(&updates)
            .separator()
            .item(&settings)
            .separator()
            .services_with_text(text("services"))
            .separator()
            .hide_with_text(text("hide"))
            .hide_others_with_text(text("hide_others"))
            .show_all_with_text(text("show_all"))
            .separator()
            .item(&quit)
            .build()?;
        let window = SubmenuBuilder::new(app, text("window"))
            .minimize_with_text(text("minimize"))
            .maximize_with_text(text("maximize"))
            .fullscreen_with_text(text("fullscreen"))
            .build()?;
        MenuBuilder::new(app)
            .items(&[&main, &file.build()?, &edit, &view, &window, &help.build()?])
            .build()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let file = file.separator().item(&settings).separator().item(&quit).build()?;
        let help = help.separator().item(&updates).item(&about).build()?;
        MenuBuilder::new(app).items(&[&file, &edit, &view, &help]).build()
    }
}
