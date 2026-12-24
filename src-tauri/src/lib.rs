pub mod event;
pub mod media;
pub mod server;
pub mod state;
pub mod window;

use std::path::Path;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::Manager;

#[derive(serde::Serialize)]
struct Mascot {
    mime: &'static str,
    bytes: Vec<u8>,
}

/// The image for `mood` in `folder`, or the `work` one if that mood is missing.
fn find_mascot(folder: &Path, mood: &str) -> Option<Mascot> {
    const TYPES: [(&str, &str); 3] =
        [("svg", "image/svg+xml"), ("png", "image/png"), ("webp", "image/webp")];
    [mood, "work"].iter().find_map(|name| {
        TYPES.iter().find_map(|&(extension, mime)| {
            let bytes = std::fs::read(folder.join(format!("{name}.{extension}"))).ok()?;
            Some(Mascot { mime, bytes })
        })
    })
}

/// The user's own mascot, read at runtime so it is never bundled. `None` means use the built-in.
#[tauri::command]
fn custom_mascot(agent: &str, mood: &str) -> Option<Mascot> {
    // Only known names reach the file system.
    if !["claude", "agy"].contains(&agent) || !["sleep", "work", "wait", "done"].contains(&mood) {
        return None;
    }
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../maskot"));
    find_mascot(&root.join(agent), mood)
}

/// The mascot's rectangle in physical pixels.
#[derive(serde::Deserialize)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[tauri::command]
fn hitbox(rect: Option<Rect>) {
    match rect {
        Some(Rect { x, y, width, height }) => println!("hitbox: {x},{y} {width}x{height}"),
        None => println!("hitbox: none"),
    }
}

#[tauri::command]
fn clicked() {
    println!("clicked");
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![custom_mascot, hitbox, clicked])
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mascot_order_and_fallback() {
        let folder = std::env::temp_dir().join(format!("mascot-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(find_mascot(&folder, "wait").is_none());
        std::fs::write(folder.join("work.webp"), "w").unwrap();
        assert_eq!(find_mascot(&folder, "wait").unwrap().mime, "image/webp");
        std::fs::write(folder.join("wait.png"), "p").unwrap();
        assert_eq!(find_mascot(&folder, "wait").unwrap().mime, "image/png");
        std::fs::write(folder.join("wait.svg"), "s").unwrap();
        assert_eq!(find_mascot(&folder, "wait").unwrap().bytes, b"s");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
