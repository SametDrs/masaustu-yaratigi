//! Whether the microphone is in use, whether the Windows session is locked, whether the user is at our
//! desktop and when the last input was.

use std::time::Duration;
use windows::core::{w, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    RRF_RT_REG_QWORD,
};
use windows::Win32::System::RemoteDesktop::{
    WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SESSION,
    WTS_SESSIONSTATE_LOCK,
};
use windows::Win32::System::StationsAndDesktops::{
    GetThreadDesktop, GetUserObjectInformationW, UOI_IO,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// Windows notes here when each program last used the microphone.
const MICROPHONE: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone");
/// The key under which programs that are not packaged have theirs.
const UNPACKAGED: &str = "NonPackaged";

/// A use that has started and not stopped.
fn using(start: Option<u64>, stop: Option<u64>) -> bool {
    start.is_some_and(|start| start != 0) && stop == Some(0)
}

fn open(parent: HKEY, name: PCWSTR) -> Option<HKEY> {
    let mut key = HKEY::default();
    // SAFETY: `name` ends in a zero, and `key` is a valid out parameter.
    let result = unsafe { RegOpenKeyExW(parent, name, None, KEY_READ, &mut key) };
    (result == ERROR_SUCCESS).then_some(key)
}

fn number(key: HKEY, name: PCWSTR) -> Option<u64> {
    let mut value = 0u64;
    let mut size = size_of::<u64>() as u32;
    // SAFETY: only a `u64` is accepted, and `size` says how much room there is.
    let result = unsafe {
        RegGetValueW(
            key,
            PCWSTR::null(),
            name,
            RRF_RT_REG_QWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    (result == ERROR_SUCCESS).then_some(value)
}

/// Whether a program listed under `key` is using the microphone. `nested`: look into `UNPACKAGED`.
fn any_using(key: HKEY, nested: bool) -> bool {
    let mut index = 0;
    loop {
        let mut name = [0u16; 256];
        let mut length = name.len() as u32;
        // SAFETY: the buffer has the given length.
        let result = unsafe {
            RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            )
        };
        if result != ERROR_SUCCESS {
            return false;
        }
        index += 1;
        let Some(program) = open(key, PCWSTR(name.as_ptr())) else { continue };
        let found = if nested && String::from_utf16_lossy(&name[..length as usize]) == UNPACKAGED {
            any_using(program, false)
        } else {
            using(
                number(program, w!("LastUsedTimeStart")),
                number(program, w!("LastUsedTimeStop")),
            )
        };
        // SAFETY: opened above and closed once.
        let _ = unsafe { RegCloseKey(program) };
        if found {
            return true;
        }
    }
}

/// `false` if the registry cannot be read.
pub fn microphone_in_use() -> bool {
    let Some(key) = open(HKEY_CURRENT_USER, MICROPHONE) else { return false };
    let used = any_using(key, true);
    // SAFETY: opened above and closed once.
    let _ = unsafe { RegCloseKey(key) };
    used
}

/// What `SessionFlags` of a level 1 answer says. Windows 7 had the two values swapped.
fn says_locked(level: u32, flags: i32) -> bool {
    level == 1 && flags as u32 == WTS_SESSIONSTATE_LOCK
}

/// `false` if Windows would not say.
pub fn locked() -> bool {
    let mut buffer = PWSTR::null();
    let mut bytes = 0;
    // SAFETY: valid out parameters. The buffer is read only if it is large enough, and freed once.
    unsafe {
        let asked = WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        );
        if asked.is_err() || buffer.is_null() {
            return false;
        }
        let locked = bytes as usize >= size_of::<WTSINFOEXW>() && {
            // Typed as text, so nothing promises the alignment.
            let info = buffer.0.cast::<WTSINFOEXW>().read_unaligned();
            info.Level == 1 && says_locked(info.Level, info.Data.WTSInfoExLevel1.SessionFlags)
        };
        WTSFreeMemory(buffer.0.cast());
        locked
    }
}

/// Whether the keyboard and the mouse belong to our desktop. Not while the user signs in, or is asked
/// for the rights of an administrator. `true` if Windows would not say. Returns at once.
pub fn at_our_desktop() -> bool {
    let mut input = BOOL(1);
    let size = size_of::<BOOL>() as u32;
    // SAFETY: the desktop of a thread needs no closing. The answer is a `BOOL`, and so is `input`.
    let asked = unsafe {
        GetThreadDesktop(GetCurrentThreadId()).and_then(|desktop| {
            let input = Some((&raw mut input).cast());
            GetUserObjectInformationW(HANDLE(desktop.0), UOI_IO, input, size, None)
        })
    };
    asked.is_err() || input.as_bool()
}

/// The time between two readings of a clock that starts over at zero every 49.7 days. `then` may
/// seem to be a little ahead of `now`, which means no time at all.
fn elapsed(then: u32, now: u32) -> Duration {
    const AHEAD: u32 = 60_000;
    let time = now.wrapping_sub(then);
    Duration::from_millis(if time > u32::MAX - AHEAD { 0 } else { time.into() })
}

/// How long ago a key or the mouse was last used. Windows tells only when, not what it was.
pub fn idle() -> Option<Duration> {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `last` is a valid out parameter with its size set. The other has no preconditions.
    unsafe { GetLastInputInfo(&mut last).as_bool().then(|| elapsed(last.dwTime, GetTickCount())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_input_clock_may_start_over() {
        assert_eq!(elapsed(1_000, 11_000), Duration::from_secs(10));
        assert_eq!(elapsed(u32::MAX - 999, 2_000), Duration::from_secs(3));
        assert_eq!(elapsed(5, 5), Duration::ZERO);
        // An input between the two readings.
        assert_eq!(elapsed(5_016, 5_000), Duration::ZERO);
        assert_eq!(elapsed(3, u32::MAX), Duration::ZERO);
        assert!(elapsed(0, 40 * 24 * 60 * 60 * 1000) > Duration::from_secs(60));
    }

    #[test]
    fn microphone_use_is_a_start_without_a_stop() {
        assert!(using(Some(5), Some(0)));
        for (start, stop) in [(Some(5), Some(6)), (Some(0), Some(0)), (None, Some(0)), (Some(5), None)] {
            assert!(!using(start, stop), "{start:?} {stop:?}");
        }
    }

    #[test]
    fn only_the_lock_flag_means_locked() {
        assert!(says_locked(1, 0));
        assert!(!says_locked(1, 1));
        assert!(!says_locked(1, -1));
        assert!(!says_locked(0, 0));
    }
}
