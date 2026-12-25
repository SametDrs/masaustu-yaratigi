//! Finding, focusing and inspecting desktop windows.

use std::collections::{HashMap, HashSet};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, COLORREF, ERROR_INVALID_PARAMETER, FILETIME, HWND, LPARAM, RECT, STILL_ACTIVE,
};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWM_CLOAKED_SHELL,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetLayeredWindowAttributes, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
    SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GWL_STYLE, GW_OWNER, LWA_ALPHA, SW_RESTORE,
    WS_CAPTION, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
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

/// The start menu, search, the lock screen and more.
const CORE_CLASS: &str = "Windows.UI.Core.CoreWindow";
/// More of the shell that can be in front: also the hidden icons of the taskbar, and the switcher
/// between windows.
const FLYOUT_CLASSES: [&str; 4] = [
    CORE_CLASS,
    "TopLevelWindowForOverflowXamlIsland",
    "NotifyIconOverflowWindow",
    "MultitaskingViewFrame",
];
/// The program that shows the lock screen on the user's own desktop, before the one to sign in.
const LOCK_SCREEN: &str = "LockApp.exe";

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

impl Rect {
    fn area(self) -> i64 {
        let length = |from: i32, to: i32| (i64::from(to) - i64::from(from)).max(0);
        length(self.left, self.right) * length(self.top, self.bottom)
    }

    /// The part that lies in both.
    fn common(self, other: Rect) -> Option<Rect> {
        let part = Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (part.area() > 0).then_some(part)
    }

    /// What is left outside `other`: above, below, to the left and to the right of it.
    fn without(self, other: Rect) -> Vec<Rect> {
        let Some(gone) = self.common(other) else { return vec![self] };
        let beside = Rect { top: gone.top, bottom: gone.bottom, ..self };
        let mut parts = vec![
            Rect { bottom: gone.top, ..self },
            Rect { top: gone.bottom, ..self },
            Rect { right: gone.left, ..beside },
            Rect { left: gone.right, ..beside },
        ];
        parts.retain(|part| part.area() > 0);
        parts
    }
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

fn class_of(hwnd: HWND) -> String {
    let mut class = [0u16; 256];
    // SAFETY: the buffer is valid; a stale handle gives no characters.
    let length = unsafe { GetClassNameW(hwnd, &mut class) };
    String::from_utf16_lossy(&class[..length.max(0) as usize])
}

/// The `DWMWA_CLOAKED` value, zero for a window that is drawn; `None` if Windows would not say.
fn cloak(hwnd: HWND) -> Option<u32> {
    let mut value = 0u32;
    // SAFETY: the attribute is a `u32`, and so is the out parameter.
    let result = unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut value).cast(), size_of::<u32>() as u32)
    };
    result.is_ok().then_some(value)
}

/// Counts as visible to Windows, but nothing is drawn on any virtual desktop.
fn cloaked(hwnd: HWND) -> bool {
    cloak(hwnd).is_some_and(hidden)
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

fn is_lock_screen(program: &str) -> bool {
    program.rsplit('\\').next().is_some_and(|name| name.eq_ignore_ascii_case(LOCK_SCREEN))
}

/// The path of the program, if Windows says it.
fn program_of(pid: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the buffer has the given length, and the handle is closed once.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let buffer = PWSTR(path.as_mut_ptr());
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer, &mut length);
        let _ = CloseHandle(process);
        read.ok()?;
    }
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

/// Whether the lock screen is in front.
pub fn lock_screen() -> bool {
    let front = handle(foreground());
    class_of(front) == CORE_CLASS && program_of(pid_of(front)).is_some_and(|p| is_lock_screen(&p))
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

fn is_shell(class: &str) -> bool {
    DESKTOP_CLASSES.contains(&class) || FLYOUT_CLASSES.contains(&class)
}

/// The process of a window that the user can be taken back to. `None` for our own windows, for the
/// desktop and other parts of the shell, and for one that is closed or hidden.
pub fn returnable(hwnd: isize) -> Option<u32> {
    let hwnd = handle(hwnd);
    let pid = pid_of(hwnd);
    // SAFETY: fails harmlessly on a stale handle.
    let shown = unsafe { IsWindowVisible(hwnd).as_bool() } && !cloaked(hwnd);
    (pid != 0 && pid != std::process::id() && shown && !is_shell(&class_of(hwnd))).then_some(pid)
}

/// Whether at least half of the window is on a monitor and not under the windows `above` it.
fn half_free(window: Rect, monitors: &[Rect], above: &[Rect]) -> bool {
    let mut free: Vec<Rect> = monitors.iter().filter_map(|m| window.common(*m)).collect();
    for cover in above {
        free = free.into_iter().flat_map(|part| part.without(*cover)).collect();
    }
    let area: i64 = free.into_iter().map(Rect::area).sum();
    area > 0 && area * 2 >= window.area()
}

/// Whether a window with these extended styles lets the user see and click what is under it. `alpha`
/// is the opacity of the whole window, if it has one.
fn see_through(style: u32, alpha: Option<u8>) -> bool {
    style & WS_EX_LAYERED.0 != 0 && (style & WS_EX_TRANSPARENT.0 != 0 || alpha == Some(0))
}

/// Whether the window hides what is under it.
fn covers(hwnd: HWND) -> bool {
    let (mut alpha, mut flags) = (0, Default::default());
    // SAFETY: the out parameters are valid, and all of these fail harmlessly on a stale handle.
    let see_through = unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        let color: Option<*mut COLORREF> = None;
        let read = GetLayeredWindowAttributes(hwnd, color, Some(&mut alpha), Some(&mut flags));
        let alpha = (read.is_ok() && flags.contains(LWA_ALPHA)).then_some(alpha);
        see_through(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32, alpha)
    };
    !see_through && cloak(hwnd).unwrap_or(0) == 0
}

/// Where the window is, without the invisible border Windows puts around it.
fn bounds(hwnd: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    let size = size_of::<RECT>() as u32;
    // SAFETY: the attribute is a `RECT`, and so is the out parameter.
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut rect).cast(), size)
            .or_else(|_| GetWindowRect(hwnd, &mut rect))
    }
    .ok()
    .map(|()| rect.into())
}

struct Above {
    window: HWND,
    ignored: HWND,
    found: bool,
    covers: Vec<Rect>,
}

unsafe extern "system" fn look_above(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `Above` passed to `EnumWindows`, alive for the whole enumeration.
    let above = unsafe { &mut *(data.0 as *mut Above) };
    if hwnd == above.window {
        above.found = true;
        return false.into();
    }
    if hwnd != above.ignored && covers(hwnd) {
        above.covers.extend(bounds(hwnd));
    }
    true.into()
}

/// Whether at least half of the window can be seen on the monitors, in front or not. `ignored` covers
/// nothing. `None` if Windows would not say. Asks no other program, so it returns at once.
pub fn in_view(window: isize, ignored: isize, monitors: &[RECT]) -> Option<bool> {
    let window = handle(window);
    // SAFETY: these fail harmlessly on a stale handle.
    if unsafe { !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() } {
        return Some(false);
    }
    // Also on another virtual desktop it is not in view.
    if cloak(window)? != 0 {
        return Some(false);
    }
    let mut above = Above { window, ignored: handle(ignored), found: false, covers: Vec::new() };
    // It goes from the topmost window down. Stopping it at the window counts as an error.
    // SAFETY: the callback only uses the pointer while `EnumWindows` runs.
    let _ = unsafe { EnumWindows(Some(look_above), LPARAM(&mut above as *mut _ as isize)) };
    if !above.found {
        return None;
    }
    let monitors: Vec<Rect> = monitors.iter().map(|monitor| (*monitor).into()).collect();
    Some(half_free(bounds(window)?, &monitors, &above.covers))
}

/// Whether the foreground window covers its whole monitor.
pub fn fullscreen() -> bool {
    let hwnd = handle(foreground());
    if hwnd.is_invalid() {
        return false;
    }
    let mut rect = RECT::default();
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: all out parameters are valid and sized.
    let maximized = unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if GetWindowRect(hwnd, &mut rect).is_err() || !GetMonitorInfoW(monitor, &mut info).as_bool()
        {
            return false;
        }
        let caption = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        // Without a taskbar a maximized window's rect also covers the monitor.
        IsZoomed(hwnd).as_bool() && caption
    };
    !maximized
        && is_fullscreen(
            rect.into(),
            info.rcMonitor.into(),
            &class_of(hwnd),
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

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }

    #[test]
    fn a_window_is_in_view_while_half_of_it_is_free() {
        let second = rect(-1000, 0, 0, 800);
        let window = rect(-900, 100, -500, 500);
        let free = |above: &[Rect]| half_free(window, &[MONITOR, second], above);
        assert!(free(&[]));
        assert!(free(&[MONITOR])); // the video fills the other monitor
        assert!(!free(&[second]));
        assert!(free(&[rect(-900, 100, -700, 500)]));
        assert!(!free(&[rect(-900, 100, -699, 500)]));
        // What two windows cover counts once.
        let (left, middle) = (rect(-900, 100, -760, 500), rect(-840, 100, -700, 500));
        assert!(free(&[left, middle, left]));
        assert!(!free(&[left, middle, rect(-520, 480, -500, 500)]));
        // A hole in the middle leaves all four sides.
        assert!(free(&[rect(-800, 200, -600, 400)]));
        assert!(!free(&[rect(-895, 105, -505, 495)]));
    }

    #[test]
    fn only_what_is_on_a_monitor_is_in_view() {
        let free = |window: Rect| half_free(window, &[MONITOR], &[]);
        assert!(free(rect(-100, 0, 100, 100)));
        assert!(!free(rect(-101, 0, 100, 100)));
        assert!(!free(rect(5000, 0, 5100, 100)));
        assert!(!free(rect(50, 50, 50, 50)));
        // Across two monitors it is whole.
        assert!(half_free(rect(-60, 0, 60, 90), &[MONITOR, rect(-1920, 0, 0, 1080)], &[]));
        assert!(!half_free(MONITOR, &[], &[]));
    }

    #[test]
    fn click_through_and_fully_transparent_windows_cover_nothing() {
        let (layered, transparent) = (WS_EX_LAYERED.0, WS_EX_TRANSPARENT.0);
        assert!(see_through(layered | transparent, None));
        assert!(see_through(layered, Some(0)));
        assert!(!see_through(layered, Some(200)));
        assert!(!see_through(layered, None));
        assert!(!see_through(transparent, None));
        assert!(!see_through(0, None));
    }

    #[test]
    fn a_window_that_is_not_shown_is_not_in_view() {
        assert_eq!(in_view(0, 0, &[]), Some(false));
    }

    #[test]
    fn nobody_is_taken_back_to_the_shell_or_to_no_window() {
        for class in ["Progman", "WorkerW", "Shell_TrayWnd", CORE_CLASS, "MultitaskingViewFrame"] {
            assert!(is_shell(class), "{class}");
        }
        for class in ["Chrome_WidgetWin_1", "CabinetWClass", "ApplicationFrameWindow", ""] {
            assert!(!is_shell(class), "{class}");
        }
        assert_eq!(returnable(0), None);
    }

    #[test]
    fn the_lock_screen_is_known_by_its_program() {
        assert!(is_lock_screen(r"C:\Windows\SystemApps\Some.Package\LockApp.exe"));
        assert!(is_lock_screen("lockapp.EXE"));
        assert!(!is_lock_screen(r"C:\LockApp.exe\SearchHost.exe"));
        assert!(!is_lock_screen(r"C:\NotLockApp.exe"));
        let own = program_of(std::process::id()).unwrap();
        assert_eq!(std::path::Path::new(&own), std::env::current_exe().unwrap());
        assert_eq!(program_of(0), None);
    }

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
