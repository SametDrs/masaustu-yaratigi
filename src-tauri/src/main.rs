#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use masaustu_yaratigi_lib::{install, launch, relay};

fn main() {
    match std::env::args_os().nth(1).as_ref().and_then(|arg| arg.to_str()) {
        Some(install::START_ARG) => launch::start(),
        Some(relay::CLAUDE_ARG) => relay::run_claude(),
        Some(relay::HOOK_ARG) => relay::run(false),
        Some(relay::STATUS_ARG) => relay::run(true),
        Some("--hook-kur") => std::process::exit(launch::hooks(true)),
        Some("--hook-kaldir") => std::process::exit(launch::hooks(false)),
        _ => masaustu_yaratigi_lib::run(),
    }
}
