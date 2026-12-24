pub mod app;
pub mod event;
pub mod install;
pub mod launch;
pub mod media;
pub mod server;
pub mod state;
pub mod window;

use std::path::{Path, PathBuf};
use tauri::AppHandle;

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

/// Where the user's own mascots are. A debug build uses the project's folder.
#[cfg(debug_assertions)]
fn mascot_roots(_: &AppHandle) -> Vec<PathBuf> {
    vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../maskot")]
}

/// Where the user's own mascots are. An installed app looks in its data folder,
/// then in the files a personal build (`tauri.kisisel.conf.json`) installs with it.
#[cfg(not(debug_assertions))]
fn mascot_roots(app: &AppHandle) -> Vec<PathBuf> {
    use tauri::Manager;
    let paths = app.path();
    [paths.app_data_dir(), paths.resource_dir()].into_iter().flatten().map(|dir| dir.join("maskot")).collect()
}

/// The user's own mascot, read at runtime so the normal build never contains it. `None` means use the built-in.
/// `async` keeps the file reads off the UI thread.
#[tauri::command(async)]
fn custom_mascot(app: AppHandle, agent: &str, mood: &str) -> Option<Mascot> {
    // Only known names reach the file system.
    if !["claude", "agy"].contains(&agent) || !["sleep", "work", "wait", "done", "angry", "sulk"].contains(&mood) {
        return None;
    }
    mascot_roots(&app).iter().find_map(|root| find_mascot(&root.join(agent), mood))
}

pub fn run() {
    tauri::Builder::default()
        // Registered first: a second copy ends before it touches anything.
        .plugin(tauri_plugin_single_instance::init(|_, _, _| {}))
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![custom_mascot, app::ready, app::hitbox, app::clicked])
        .setup(|app| app::start(app))
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                app::shutdown(app);
            }
        });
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
