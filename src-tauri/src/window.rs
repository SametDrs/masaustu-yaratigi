//! Finding, focusing and inspecting desktop windows.

use std::collections::{HashMap, HashSet};
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, SetForegroundWindow,
    ShowWindow, GWL_STYLE, GW_OWNER, SW_RESTORE, WS_CAPTION,
};

/// Console shells can report a window that is not the one the user looks at.
const SHELLS: [&str; 5] = ["powershell.exe", "pwsh.exe", "cmd.exe", "bash.exe", "conhost.exe"];
const DESKTOP_CLASSES: [&str; 5] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "XamlExplorerHostIslandWindow",
];

struct Process {
    pid: u32,
    parent: u32,
    exe: String,
    /// Visible, unowned top-level windows.
    windows: Vec<isize>,
}

#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

/// The first window found walking from `pid` up through its parents.
fn pick_window(pid: u32, processes: &[Process]) -> Option<isize> {
    let by_pid: HashMap<u32, &Process> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut seen = HashSet::new();
    let mut next = pid;
    while seen.insert(next) {
        let process = by_pid.get(&next)?;
        let exe = process.exe.to_ascii_lowercase();
        // Nothing above the shell of the desktop belongs to the session.
        if exe == "explorer.exe" {
            return None;
        }
        if !SHELLS.contains(&exe.as_str()) {
            if let Some(window) = process.windows.first() {
                return Some(*window);
            }
        }
        next = process.parent;
    }
    None
}

fn is_fullscreen(window: Rect, monitor: Rect, class: &str, own: bool) -> bool {
    !own
        && !DESKTOP_CLASSES.contains(&class)
        && window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut _)
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: an invalid handle only leaves `pid` at zero.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the map passed to `EnumWindows`, alive for the whole enumeration.
    let windows = unsafe { &mut *(data.0 as *mut HashMap<u32, Vec<isize>>) };
    // SAFETY: `hwnd` comes from the enumeration.
    let main = unsafe {
        IsWindowVisible(hwnd).as_bool() && GetWindow(hwnd, GW_OWNER).map_or(true, |o| o.is_invalid())
    };
    if main {
        windows.entry(pid_of(hwnd)).or_default().push(hwnd.0 as isize);
    }
    true.into()
}

fn processes() -> windows::core::Result<Vec<Process>> {
    let mut windows: HashMap<u32, Vec<isize>> = HashMap::new();
    // SAFETY: the callback only uses the pointer while `EnumWindows` runs.
    unsafe { EnumWindows(Some(collect), LPARAM(&mut windows as *mut _ as isize))? };

    let mut list = Vec::new();
    // SAFETY: `entry` has its size set, and the snapshot is closed once.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let length = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            list.push(Process {
                pid: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                exe: String::from_utf16_lossy(&entry.szExeFile[..length]),
                windows: windows.remove(&entry.th32ProcessID).unwrap_or_default(),
            });
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    Ok(list)
}

/// The window of the terminal or app that `pid` runs in.
pub fn window_of(pid: u32) -> Option<isize> {
    pick_window(pid, &processes().ok()?)
}

pub fn foreground() -> isize {
    // SAFETY: no preconditions.
    unsafe { GetForegroundWindow().0 as isize }
}

pub fn focus(hwnd: isize) -> bool {
    let hwnd = handle(hwnd);
    // SAFETY: these calls fail harmlessly on a stale handle.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd).as_bool()
    }
}

/// Whether the foreground window covers its whole monitor.
pub fn fullscreen() -> bool {
    let hwnd = handle(foreground());
    if hwnd.is_invalid() {
        return false;
    }
    let mut rect = RECT::default();
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut class = [0u16; 256];
    // SAFETY: all out parameters are valid and sized.
    let (length, maximized) = unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if GetWindowRect(hwnd, &mut rect).is_err() || !GetMonitorInfoW(monitor, &mut info).as_bool()
        {
            return false;
        }
        let caption = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        // Without a taskbar a maximized window's rect also covers the monitor.
        (GetClassNameW(hwnd, &mut class), IsZoomed(hwnd).as_bool() && caption)
    };
    let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
    !maximized
        && is_fullscreen(
            rect.into(),
            info.rcMonitor.into(),
            &class,
            pid_of(hwnd) == std::process::id(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, parent: u32, exe: &str, windows: &[isize]) -> Process {
        Process { pid, parent, exe: exe.into(), windows: windows.to_vec() }
    }

    #[test]
    fn shell_between_claude_and_terminal_is_skipped() {
        let list = [
            process(3, 2, "claude.exe", &[]),
            process(2, 1, "PowerShell.exe", &[20]),
            process(1, 0, "warp.exe", &[10]),
        ];
        assert_eq!(pick_window(3, &list), Some(10));
    }

    #[test]
    fn explorer_is_never_chosen() {
        let list = [
            process(3, 2, "claude.exe", &[]),
            process(2, 1, "explorer.exe", &[20]),
            process(1, 0, "other.exe", &[10]),
        ];
        assert_eq!(pick_window(3, &list), None);
        assert_eq!(pick_window(2, &list), None);
    }

    #[test]
    fn parent_cycle_terminates() {
        let list = [process(1, 2, "a.exe", &[]), process(2, 1, "b.exe", &[])];
        assert_eq!(pick_window(1, &list), None);
    }

    #[test]
    fn no_window_gives_none() {
        let list = [process(2, 1, "claude.exe", &[])];
        assert_eq!(pick_window(2, &list), None);
        assert_eq!(pick_window(99, &list), None);
    }

    const MONITOR: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn maximized_window_is_not_fullscreen() {
        let maximized = Rect { left: -8, top: -8, right: 1928, bottom: 1040 };
        assert!(!is_fullscreen(maximized, MONITOR, "Chrome_WidgetWin_1", false));
    }

    #[test]
    fn borderless_fullscreen_window() {
        assert!(is_fullscreen(MONITOR, MONITOR, "Chrome_WidgetWin_1", false));
    }

    #[test]
    fn desktop_and_shell_are_not_fullscreen() {
        for class in ["Progman", "WorkerW", "Shell_TrayWnd"] {
            assert!(!is_fullscreen(MONITOR, MONITOR, class, false));
        }
    }

    #[test]
    fn own_overlay_is_not_fullscreen() {
        assert!(!is_fullscreen(MONITOR, MONITOR, "Tauri Window", true));
    }
}
