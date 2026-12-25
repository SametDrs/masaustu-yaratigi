//! Finding, focusing and inspecting desktop windows.

use std::collections::{HashMap, HashSet};
use windows::core::BOOL;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_PARAMETER, FILETIME, HWND, LPARAM, RECT, STILL_ACTIVE,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWM_CLOAKED_SHELL};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, SetForegroundWindow,
    ShowWindow, GWL_EXSTYLE, GWL_STYLE, GW_OWNER, SW_RESTORE, WS_CAPTION, WS_EX_TOOLWINDOW,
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
    /// Creation time, if it could be read.
    created: Option<u64>,
    /// Main windows, topmost first.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Life {
    /// With its creation time, which tells it from a later process with the same id.
    Running(u64),
    Gone,
    /// Windows would not say.
    Unknown,
}

/// The first process with a window, walking from `pid` up through its parents. Of several windows
/// the earliest in `prefer` wins, then the topmost.
fn pick_window(pid: u32, processes: &[Process], prefer: &[isize]) -> Option<isize> {
    let by_pid: HashMap<u32, &Process> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut seen = HashSet::new();
    let mut next = pid;
    let mut child: Option<&Process> = None;
    while seen.insert(next) {
        let process = *by_pid.get(&next)?;
        // A parent younger than its child only took over the id of the real one. No window is
        // better than a wrong one, which would silence alerts.
        if child.is_some_and(|c| process.created.is_none() || process.created > c.created) {
            return None;
        }
        let exe = process.exe.to_ascii_lowercase();
        // Nothing above the shell of the desktop belongs to the session.
        if exe == "explorer.exe" {
            return None;
        }
        if !SHELLS.contains(&exe.as_str()) {
            let preferred = prefer.iter().find(|w| process.windows.contains(w));
            if let Some(window) = preferred.or(process.windows.first()) {
                return Some(*window);
            }
        }
        child = Some(process);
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

/// Whether a `DWMWA_CLOAKED` value means the window is of no use. The shell only cloaks the windows
/// on other virtual desktops, and the user can go back to those.
fn hidden(cloak: u32) -> bool {
    cloak & !DWM_CLOAKED_SHELL != 0
}

/// Counts as visible to Windows, but nothing is drawn on any virtual desktop.
fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    // SAFETY: the attribute is a `u32`, and so is the out parameter.
    let result = unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut value).cast(), size_of::<u32>() as u32)
    };
    result.is_ok() && hidden(value)
}

/// Whether the window is one the user sees as an app's own: visible, unowned and not a tool.
pub(crate) fn is_main(hwnd: HWND) -> bool {
    // SAFETY: these fail harmlessly on a stale handle.
    unsafe {
        IsWindowVisible(hwnd).as_bool()
            && GetWindow(hwnd, GW_OWNER).map_or(true, |o| o.is_invalid())
            && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
            && !cloaked(hwnd)
    }
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the map passed to `EnumWindows`, alive for the whole enumeration.
    let windows = unsafe { &mut *(data.0 as *mut HashMap<u32, Vec<isize>>) };
    if is_main(hwnd) {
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
                created: match life(entry.th32ProcessID) {
                    Life::Running(created) => Some(created),
                    _ => None,
                },
                windows: windows.remove(&entry.th32ProcessID).unwrap_or_default(),
            });
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    Ok(list)
}

/// The window of the terminal or app that `pid` runs in. If it has several, those in `prefer` win.
pub fn window_of(pid: u32, prefer: &[isize]) -> Option<isize> {
    pick_window(pid, &processes().ok()?, prefer)
}

pub fn life(pid: u32) -> Life {
    // SAFETY: all out parameters are valid, and the handle is closed once.
    unsafe {
        let process = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(process) => process,
            Err(error) if error.code() == ERROR_INVALID_PARAMETER.to_hresult() => return Life::Gone,
            Err(_) => return Life::Unknown,
        };
        // An ended process can still be opened while something holds a handle to it.
        let mut code = 0;
        let (mut created, mut other) = (FILETIME::default(), [FILETIME::default(); 3]);
        let [exit, kernel, user] = &mut other;
        let read = GetExitCodeProcess(process, &mut code)
            .and_then(|()| GetProcessTimes(process, &mut created, exit, kernel, user));
        let _ = CloseHandle(process);
        match read {
            Err(_) => Life::Unknown,
            Ok(()) if code != STILL_ACTIVE.0 as u32 => Life::Gone,
            Ok(()) => Life::Running(
                u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime),
            ),
        }
    }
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
    use windows::Win32::Graphics::Dwm::{DWM_CLOAKED_APP, DWM_CLOAKED_INHERITED};

    /// Created in the order of the ids.
    fn process(pid: u32, parent: u32, exe: &str, windows: &[isize]) -> Process {
        let created = Some(pid.into());
        Process { pid, parent, exe: exe.into(), created, windows: windows.to_vec() }
    }

    #[test]
    fn shell_between_claude_and_terminal_is_skipped() {
        let list = [
            process(3, 2, "claude.exe", &[]),
            process(2, 1, "PowerShell.exe", &[20]),
            process(1, 0, "warp.exe", &[10]),
        ];
        assert_eq!(pick_window(3, &list, &[]), Some(10));
    }

    #[test]
    fn younger_parent_is_a_reused_id() {
        let mut list = [process(3, 1, "claude.exe", &[]), process(1, 0, "chrome.exe", &[10])];
        assert_eq!(pick_window(3, &list, &[]), Some(10));
        list[1].created = Some(4);
        assert_eq!(pick_window(3, &list, &[]), None);
        list[1].created = None;
        assert_eq!(pick_window(3, &list, &[]), None);
    }

    #[test]
    fn preferred_window_wins_only_in_the_owning_process() {
        let list = [
            process(3, 1, "claude.exe", &[]),
            process(2, 0, "chrome.exe", &[20]),
            process(1, 0, "warp.exe", &[10, 11, 12]),
        ];
        assert_eq!(pick_window(3, &list, &[12, 11]), Some(12));
        assert_eq!(pick_window(3, &list, &[20, 11]), Some(11));
        assert_eq!(pick_window(3, &list, &[20, 0]), Some(10));
    }

    #[test]
    fn life_of_real_processes() {
        let own = life(std::process::id());
        assert!(matches!(own, Life::Running(created) if created > 0));
        assert_eq!(life(std::process::id()), own);
        let mut child = std::process::Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
        child.wait().unwrap();
        // `child` still holds its handle here.
        assert_eq!(life(child.id()), Life::Gone);
    }

    #[test]
    fn explorer_is_never_chosen() {
        let list = [
            process(3, 2, "claude.exe", &[]),
            process(2, 1, "explorer.exe", &[20]),
            process(1, 0, "other.exe", &[10]),
        ];
        assert_eq!(pick_window(3, &list, &[]), None);
        assert_eq!(pick_window(2, &list, &[]), None);
    }

    #[test]
    fn parent_cycle_terminates() {
        let mut list = [process(1, 2, "a.exe", &[]), process(2, 1, "b.exe", &[])];
        list[1].created = list[0].created;
        assert_eq!(pick_window(1, &list, &[]), None);
    }

    #[test]
    fn no_window_gives_none() {
        let list = [process(2, 1, "claude.exe", &[])];
        assert_eq!(pick_window(2, &list, &[]), None);
        assert_eq!(pick_window(99, &list, &[]), None);
    }

    #[test]
    fn only_windows_on_other_virtual_desktops_may_be_cloaked() {
        assert!(!hidden(0));
        assert!(!hidden(DWM_CLOAKED_SHELL));
        assert!(hidden(DWM_CLOAKED_APP));
        assert!(hidden(DWM_CLOAKED_APP | DWM_CLOAKED_SHELL));
        assert!(hidden(DWM_CLOAKED_INHERITED));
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
