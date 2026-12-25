//! The monitors, and which of them shows the playing video. `video_screen` blocks on WinRT calls:
//! never use it on the engine or the UI thread.

use crate::media;
use crate::window;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, MONITORINFOF_PRIMARY,
};

/// A monitor, in physical pixels of the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Windows' device name, which tells the monitors apart.
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Firefox names itself after the folder it is installed in: these are the default ones.
const FIREFOX: [&str; 2] = ["308046b0af4a39cb", "e7cf176e110c211b"];
/// Browsers may add a profile to their id, after a dot.
const BROWSERS: [&str; 6] = ["chrome", "msedge", "brave", "opera", "vivaldi", "firefox"];

/// What is known of a main window.
struct Candidate {
    /// File name of its program.
    exe: String,
    /// Only packaged apps have one that can be read.
    aumid: Option<String>,
    title: String,
}

/// Whether a media session with `app` as its `SourceAppUserModelId` belongs to the window.
fn belongs(app: &str, window: &Candidate) -> bool {
    let app = app.to_ascii_lowercase();
    if window.aumid.as_ref().is_some_and(|id| id.eq_ignore_ascii_case(&app)) {
        return true;
    }
    let exe = window.exe.to_ascii_lowercase();
    let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
    if stem.is_empty() {
        return false;
    }
    let first = app.split(['.', '-']).next().unwrap_or_default();
    app == exe
        || app == stem
        || (BROWSERS.contains(&stem) && first == stem)
        || (stem == "firefox" && FIREFOX.contains(&app.as_str()))
}

/// The window showing what plays, given `(app, title)` of the playing sessions and the windows
/// topmost first: one whose title names the media, otherwise the topmost of a playing app.
fn pick(playing: &[(String, String)], windows: &[Candidate]) -> Option<usize> {
    let titled = |window: &Candidate| {
        let shown = window.title.to_lowercase();
        playing.iter().any(|(app, title)| {
            !title.is_empty() && belongs(app, window) && shown.contains(&title.to_lowercase())
        })
    };
    windows.iter().position(titled).or_else(|| {
        windows.iter().position(|window| playing.iter().any(|(app, _)| belongs(app, window)))
    })
}

fn text(units: &[u16]) -> String {
    let length = units.iter().position(|c| *c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..length])
}

fn info(monitor: HMONITOR) -> Option<(Screen, bool)> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: the size says that there is room for the name too.
    let read = unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) };
    if !read.as_bool() {
        return None;
    }
    let area = info.monitorInfo.rcMonitor;
    let screen = Screen {
        name: text(&info.szDevice),
        x: area.left,
        y: area.top,
        width: area.right - area.left,
        height: area.bottom - area.top,
    };
    Some((screen, info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0))
}

unsafe extern "system" fn monitor(handle: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the list passed to `EnumDisplayMonitors`, alive for the whole enumeration.
    let list = unsafe { &mut *(data.0 as *mut Vec<(Screen, bool)>) };
    list.extend(info(handle));
    true.into()
}

/// The monitors, the primary one first. Returns at once.
pub fn screens() -> Vec<Screen> {
    let mut list: Vec<(Screen, bool)> = Vec::new();
    // SAFETY: the callback only uses the pointer while the call runs.
    let _ = unsafe {
        EnumDisplayMonitors(None, None, Some(monitor), LPARAM(&mut list as *mut _ as isize))
    };
    list.sort_by_key(|(_, primary)| !primary);
    list.into_iter().map(|(screen, _)| screen).collect()
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the list passed to `EnumWindows`, alive for the whole enumeration.
    let list = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
    if window::is_main(hwnd) {
        list.push(hwnd);
    }
    true.into()
}

unsafe extern "system" fn core_window(hwnd: HWND, data: LPARAM) -> BOOL {
    let mut class = [0u16; 64];
    // SAFETY: the buffer is valid, and `data` is the pid passed to `EnumChildWindows`.
    unsafe {
        GetClassNameW(hwnd, &mut class);
        if text(&class) == "Windows.UI.Core.CoreWindow" {
            GetWindowThreadProcessId(hwnd, Some(data.0 as *mut u32));
            return false.into();
        }
    }
    true.into()
}

/// The program and package of a process.
fn program(pid: u32) -> (String, Option<String>) {
    // SAFETY: the buffers have the given lengths, and the handle is closed once.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return Default::default();
        };
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let path = if read.is_ok() { text(&path) } else { String::new() };
        let mut id = [0u16; 256];
        let mut length = id.len() as u32;
        let packaged =
            GetApplicationUserModelId(process, &mut length, Some(PWSTR(id.as_mut_ptr())));
        let _ = CloseHandle(process);
        let exe = path.rsplit('\\').next().unwrap_or_default().to_owned();
        (exe, (packaged == ERROR_SUCCESS).then(|| text(&id)))
    }
}

fn candidate(hwnd: HWND) -> Candidate {
    let mut pid = 0;
    let mut title = [0u16; 512];
    // SAFETY: all out parameters are valid; a stale handle leaves them empty.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        GetWindowTextW(hwnd, &mut title);
    }
    let (mut exe, mut aumid) = program(pid);
    // Store apps sit in a frame of another process.
    if exe.eq_ignore_ascii_case("ApplicationFrameHost.exe") {
        let mut inner = 0u32;
        // SAFETY: `inner` outlives the enumeration.
        let _ = unsafe {
            EnumChildWindows(Some(hwnd), Some(core_window), LPARAM(&mut inner as *mut _ as isize))
        };
        if inner != 0 {
            (exe, aumid) = program(inner);
        }
    }
    Candidate { exe, aumid, title: text(&title) }
}

/// The monitor of the window showing what plays; `None` if nothing plays, no window matches or the
/// window is minimised.
pub fn video_screen() -> Option<Screen> {
    let playing = media::playing_apps();
    if playing.is_empty() {
        return None;
    }
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only uses the pointer while `EnumWindows` runs.
    unsafe { EnumWindows(Some(collect), LPARAM(&mut handles as *mut _ as isize)) }.ok()?;
    let windows: Vec<Candidate> = handles.iter().map(|hwnd| candidate(*hwnd)).collect();
    let hwnd = handles[pick(&playing, &windows)?];
    // SAFETY: both fail harmlessly on a stale handle.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            return None;
        }
        info(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)).map(|(screen, _)| screen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(exe: &str, title: &str) -> Candidate {
        Candidate { exe: exe.into(), aumid: None, title: title.into() }
    }

    fn playing(app: &str, title: &str) -> Vec<(String, String)> {
        vec![(app.into(), title.into())]
    }

    #[test]
    fn session_ids_are_matched_to_programs() {
        for (app, exe) in [
            ("MSEdge", "msedge.exe"),
            ("Chrome", "chrome.exe"),
            ("Chrome.Profile1", "chrome.exe"),
            ("vlc.exe", "VLC.exe"),
            ("Spotify.exe", "Spotify.exe"),
            ("308046B0AF4A39CB", "firefox.exe"),
            ("Firefox-308046B0AF4A39CB", "firefox.exe"),
        ] {
            assert!(belongs(app, &window(exe, "")), "{app}");
        }
        for (app, exe) in [("Chrome", "msedge.exe"), ("", ""), ("vlc.exe", "mpv.exe"), ("x.y", "x.exe")] {
            assert!(!belongs(app, &window(exe, "")), "{app} {exe}");
        }
        let store = Candidate { aumid: Some("A.B_c!App".into()), ..window("x.exe", "") };
        assert!(belongs("a.b_c!app", &store));
    }

    #[test]
    fn the_title_wins_over_the_order() {
        let windows = [
            window("code.exe", "Film"),
            window("chrome.exe", "Posta"),
            window("chrome.exe", "FİLM adı - YouTube"),
        ];
        assert_eq!(pick(&playing("Chrome", "Film adı"), &windows), Some(1));
        assert_eq!(pick(&playing("Chrome", "YouTube"), &windows), Some(2));
        assert_eq!(pick(&playing("Chrome", ""), &windows), Some(1));
        assert_eq!(pick(&playing("vlc.exe", "Film"), &windows), None);
        assert_eq!(pick(&[], &windows), None);
    }
}
