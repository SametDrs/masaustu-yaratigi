#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use masaustu_yaratigi_lib::{install, launch};

fn main() {
    match std::env::args_os().nth(1).as_ref().and_then(|arg| arg.to_str()) {
        Some(install::START_ARG) => launch::start(),
        Some("--hook-kur") => std::process::exit(launch::hooks(true)),
        Some("--hook-kaldir") => std::process::exit(launch::hooks(false)),
        _ => masaustu_yaratigi_lib::run(),
    }
}
