pub mod event;
pub mod media;
pub mod server;
pub mod state;
pub mod window;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::Manager;

/// The user's own mascot, read at runtime so it is never bundled. `None` means use Pıtır.
#[tauri::command]
fn custom_mascot() -> Option<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../maskot/claude/wait.svg");
    std::fs::read_to_string(path).ok()
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![custom_mascot])
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .ok_or("window `main` is missing")?;
            let monitor = window.primary_monitor()?.ok_or("no primary monitor")?;
            window.set_position(*monitor.position())?;
            window.set_size(*monitor.size())?;
            window.set_ignore_cursor_events(true)?;
            window.show()?;
            let quit = MenuItem::with_id(app, "quit", "Çık", true, None::<&str>)?;
            let icon = app.default_window_icon().ok_or("app icon is missing")?;
            TrayIconBuilder::new()
                .icon(icon.clone())
                .tooltip("Masaüstü Yaratığı")
                .menu(&Menu::with_items(app, &[&quit])?)
                .on_menu_event(|app, event| {
                    if event.id() == "quit" {
                        app.exit(0);
                    }
                })
                .build(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
