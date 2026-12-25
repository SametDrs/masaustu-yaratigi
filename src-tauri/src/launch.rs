//! The command line, which never starts Tauri itself: `--baslat` for Claude Code's session start
//! hook, `--hook-kur` and `--hook-kaldir` for the installer. What agy runs is in `relay.rs`.

use crate::{agy, install, relay};
use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::IntoRawHandle;
use std::path::Path;
use std::time::Duration;
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_UNKNOWN};
use windows::Win32::System::Console::{
    AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
};
use windows::Win32::System::Threading::{
    CreateProcessW, OpenMutexW, CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP,
    DETACHED_PROCESS, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
    SYNCHRONIZATION_SYNCHRONIZE,
};

/// The mutex of `tauri-plugin-single-instance`: it exists while the app runs.
const INSTANCE: PCWSTR = w!("com.masaustuyaratigi.app-sim");

/// What the app is started with to know the process of the session that needs it.
const SESSION_ARG: &str = "--oturum";
/// How often, and how long apart, a running app is told about the session. It may be just starting
/// or just ending.
const TELLS: u32 = 15;
const TELL_AGAIN: Duration = Duration::from_millis(100);

/// The process that `start` named.
pub fn session() -> Option<u32> {
    let mut args = std::env::args().skip_while(|arg| arg != SESSION_ARG);
    args.nth(1)?.parse().ok()
}

/// Starts the app, or tells the one that runs about the session. Says nothing and reports no failure: what a session start hook
/// prints goes into Claude's context. Two calls at once may both start it; the single instance
/// plugin then ends the second copy.
pub fn start() {
    let session = relay::session();
    for _ in 0..TELLS {
        if !running() {
            break;
        }
        if session.is_none_or(|pid| relay::opened(pid).is_ok()) {
            return;
        }
        std::thread::sleep(TELL_AGAIN);
    }
    if running() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    // Leaving the hook's job keeps the app alive when the job ends, but not every job allows it.
    if spawn(&exe, session, CREATE_BREAKAWAY_FROM_JOB).is_err() {
        let _ = spawn(&exe, session, PROCESS_CREATION_FLAGS(0));
    }
}

pub(crate) fn running() -> bool {
    // SAFETY: the name is a terminated constant.
    let Ok(mutex) = (unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, INSTANCE) }) else {
        return false;
    };
    // SAFETY: just opened, and closed only here.
    let _ = unsafe { CloseHandle(mutex) };
    true
}

/// Not `std::process::Command`: it hands down every inheritable handle, and whoever reads the
/// hook's output would then wait for as long as the app runs.
fn spawn(exe: &Path, session: Option<u32>, extra: PROCESS_CREATION_FLAGS) -> windows::core::Result<()> {
    let wide = |text: &OsStr| text.encode_wide().chain([0]).collect::<Vec<u16>>();
    let mut quoted = OsString::from("\"");
    quoted.push(exe);
    quoted.push("\"");
    if let Some(pid) = session {
        quoted.push(format!(" {SESSION_ARG} {pid}"));
    }
    let application = wide(exe.as_os_str());
    let mut line = wide(&quoted);
    // Not the hook's working folder: the app would keep the user's project from being removed.
    let folder = wide(exe.parent().unwrap_or(exe).as_os_str());
    let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: the strings are terminated and, like the structs, outlive the call.
    unsafe {
        CreateProcessW(
            PCWSTR(application.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false, // no handle is inherited
            DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | extra,
            None,
            PCWSTR(folder.as_ptr()),
            &startup,
            &mut process,
        )?;
        let _ = CloseHandle(process.hThread);
        let _ = CloseHandle(process.hProcess);
    }
    Ok(())
}

/// The exit code of `--hook-kur` (`add`) and `--hook-kaldir`. Only the latter, which the uninstaller
/// runs, is about agy too. An error in one file does not keep the others.
pub fn hooks(add: bool) -> i32 {
    let claude = install::update_settings(add);
    let agy = if add { Ok(()) } else { agy::remove(agy::Part::Hooks) };
    let errors: Vec<_> = [claude, agy].into_iter().filter_map(Result::err).collect();
    if errors.is_empty() {
        return 0;
    }
    complain(&errors.join("\n"));
    1
}

/// Writes to stderr. A release build has no console of its own, so unless stderr goes somewhere,
/// it borrows the console of whoever started it.
fn complain(reason: &str) {
    // SAFETY: any handle value is accepted, and the console handle stays open until exit.
    unsafe {
        let stderr = GetStdHandle(STD_ERROR_HANDLE).unwrap_or_default();
        if GetFileType(stderr) == FILE_TYPE_UNKNOWN && AttachConsole(ATTACH_PARENT_PROCESS).is_ok() {
            if let Ok(console) = OpenOptions::new().read(true).write(true).open("CONOUT$") {
                let _ = SetStdHandle(STD_ERROR_HANDLE, HANDLE(console.into_raw_handle()));
            }
        }
    }
    let _ = writeln!(std::io::stderr(), "{reason}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_name_follows_the_identifier() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let expected = format!("{}-sim", config["identifier"].as_str().unwrap());
        // SAFETY: a terminated constant.
        assert_eq!(unsafe { INSTANCE.to_string() }.unwrap(), expected);
    }
}
