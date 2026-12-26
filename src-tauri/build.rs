fn main() {
    // Listed commands need a permission, so each page only reaches those its capability names.
    let commands = tauri_build::AppManifest::new().commands(&[
        "hitbox",
        "hold",
        "cross",
        "clicked",
        "sessions",
        "ready",
        "custom_mascot",
        "set_home",
        "meet",
        "reset_home",
        "panel",
        "change_settings",
        "pick_picture",
        "draft_picture",
        "clear_draft",
        "add_mascot",
        "remove_mascot",
        "hook_status",
        "set_hooks",
        "last_events",
        "agy_status",
        "set_agy",
        "demo",
        "open_releases",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("tauri build failed");
}
