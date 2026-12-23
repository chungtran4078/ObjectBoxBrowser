//! The menu bar. Its entries only name an action, which the page runs.
use tauri::menu::{Menu, MenuBuilder, MenuItem, SubmenuBuilder};
use tauri::{App, Emitter, Wry};

pub fn attach(app: &App) -> tauri::Result<()> {
    app.set_menu(build(app)?)?;
    app.on_menu_event(|app, event| {
        let _ = app.emit("menu", event.id().as_ref());
    });
    Ok(())
}

fn build(app: &App) -> tauri::Result<Menu<Wry>> {
    let item = |id: &str, text: &str, keys: Option<&str>| {
        MenuItem::with_id(app, id, text, true, keys.map(|key| format!("CmdOrCtrl+{key}")))
    };
    let about = item("about", "About ObjectBox Browser", None)?;
    let file = SubmenuBuilder::new(app, "File")
        .item(&item("open", "Open…", Some("O"))?)
        .item(&item("scan", "Scan Folder…", None)?)
        .separator()
        .item(&item("new_sql", "New SQL Tab", Some("T"))?)
        .item(&item("reload", "Reload File", Some("R"))?)
        .item(&item("export", "Export…", Some("E"))?)
        .separator()
        .item(&item("close", "Close Tab or File", Some("W"))?);
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let view = SubmenuBuilder::new(app, "View")
        .item(&item("palette", "Go to…", Some("K"))?)
        .item(&item(
            "history",
            "Query History",
            Some(if cfg!(target_os = "macos") { "Y" } else { "H" }),
        )?)
        .build()?;
    let help = SubmenuBuilder::new(app, "Help").item(&item(
        "repository",
        "ObjectBox Browser on GitHub",
        None,
    )?);

    #[cfg(target_os = "macos")]
    {
        // The first menu carries the name of the app.
        let main = SubmenuBuilder::new(app, "ObjectBox Browser")
            .item(&about)
            .separator()
            .services()
            .separator()
            .hide()
            .hide_others()
            .show_all()
            .separator()
            .quit()
            .build()?;
        let window =
            SubmenuBuilder::new(app, "Window").minimize().maximize().fullscreen().build()?;
        MenuBuilder::new(app)
            .items(&[&main, &file.build()?, &edit, &view, &window, &help.build()?])
            .build()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let file = file.separator().quit().build()?;
        let help = help.separator().item(&about).build()?;
        MenuBuilder::new(app).items(&[&file, &edit, &view, &help]).build()
    }
}
