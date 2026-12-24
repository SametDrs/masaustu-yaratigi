use tauri::Manager;

mod spike;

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
            spike::register(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
