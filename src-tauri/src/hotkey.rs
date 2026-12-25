//! The global shortcut Ctrl+Alt+Y, on a thread of its own with its message loop.

use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_QUIT,
};

const ID: i32 = 1;
const KEY: u8 = b'Y';

struct Listener {
    thread: u32,
    handle: JoinHandle<()>,
}

impl Listener {
    /// Ends the thread, which releases the shortcut.
    fn end(self) {
        // While `handle` is open, Windows gives the number of the thread to no other.
        while !self.handle.is_finished() {
            // SAFETY: no pointers. The thread has a message queue since before it answered.
            if unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok() {
                break;
            }
            // The queue is full, or the thread is just ending.
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = self.handle.join();
    }
}

#[derive(Default)]
struct Switch {
    /// While the shortcut is registered.
    listener: Option<Listener>,
    stopped: bool,
}

pub struct Hotkey {
    /// Registers the shortcut; `None` if another program has it.
    start: Box<dyn Fn() -> Option<Listener> + Send + Sync>,
    switch: Mutex<Switch>,
}

impl Hotkey {
    pub fn new(pressed: impl Fn() + Send + Sync + 'static) -> Self {
        let pressed = Arc::new(pressed);
        Self::with(move || listen(pressed.clone()))
    }

    fn with(start: impl Fn() -> Option<Listener> + Send + Sync + 'static) -> Self {
        Self { start: Box::new(start), switch: Mutex::default() }
    }

    /// Switches the shortcut on or off; asking again for "on" retries a registration that failed.
    /// Returns `false` only if it is to be on and another program has it.
    pub fn set(&self, on: bool) -> bool {
        let mut switch = self.switch.lock().unwrap_or_else(PoisonError::into_inner);
        if switch.stopped {
            return true;
        }
        // A thread that ended by itself listens no more.
        let alive = switch.listener.as_ref().is_some_and(|l| !l.handle.is_finished());
        if on && alive {
            return true;
        }
        if let Some(listener) = switch.listener.take() {
            listener.end();
        }
        if on {
            switch.listener = (self.start)();
        }
        !on || switch.listener.is_some()
    }

    /// Switches the shortcut off for good: the app is ending.
    pub fn stop(&self) {
        let mut switch = self.switch.lock().unwrap_or_else(PoisonError::into_inner);
        switch.stopped = true;
        if let Some(listener) = switch.listener.take() {
            listener.end();
        }
    }
}

fn listen(pressed: Arc<impl Fn() + Send + Sync + 'static>) -> Option<Listener> {
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let mut message = MSG::default();
        // SAFETY: `message` is a valid out parameter. The key is registered to this thread and
        // released by it.
        unsafe {
            // Makes the queue, so that a message can be posted as soon as we answer.
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            let modifiers = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
            let registered = RegisterHotKey(None, ID, modifiers, KEY.into()).is_ok();
            let _ = tx.send(registered.then(|| GetCurrentThreadId()));
            if !registered {
                return;
            }
            // 0 is `WM_QUIT`, -1 an error.
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if message.message == WM_HOTKEY {
                    pressed();
                }
            }
            let _ = UnregisterHotKey(None, ID);
        }
    });
    let thread = rx.recv().ok().flatten()?;
    Some(Listener { thread, handle })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    /// A listener without the real shortcut, which another program may have.
    fn deaf() -> Option<Listener> {
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            let mut message = MSG::default();
            // SAFETY: `message` is a valid out parameter.
            unsafe {
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                tx.send(GetCurrentThreadId()).unwrap();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
            }
        });
        Some(Listener { thread: rx.recv().unwrap(), handle })
    }

    /// Also counts how often it was registered.
    fn hotkey() -> (Hotkey, Arc<AtomicU32>) {
        let starts = Arc::new(AtomicU32::new(0));
        let counted = starts.clone();
        let start = move || {
            counted.fetch_add(1, SeqCst);
            deaf()
        };
        (Hotkey::with(start), starts)
    }

    #[test]
    fn it_is_registered_once_until_switched_off() {
        let (hotkey, starts) = hotkey();
        assert!(hotkey.set(false) && hotkey.set(true) && hotkey.set(true));
        assert_eq!(starts.load(SeqCst), 1);
        assert!(hotkey.set(false));
        assert!(hotkey.switch.lock().unwrap().listener.is_none());
        assert!(hotkey.set(true));
        assert_eq!(starts.load(SeqCst), 2);
        hotkey.stop();
    }

    #[test]
    fn a_listener_that_ended_by_itself_is_replaced() {
        let (hotkey, starts) = hotkey();
        let end = || {
            let switch = hotkey.switch.lock().unwrap();
            let listener = switch.listener.as_ref().unwrap();
            // SAFETY: no pointers.
            unsafe { PostThreadMessageW(listener.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.unwrap();
            while !listener.handle.is_finished() {
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        assert!(hotkey.set(true));
        end();
        assert!(hotkey.set(true));
        assert_eq!(starts.load(SeqCst), 2);
        end();
        assert!(hotkey.set(false)); // nothing is left to tell
        assert!(hotkey.switch.lock().unwrap().listener.is_none());
    }

    #[test]
    fn a_taken_shortcut_is_told_and_tried_again() {
        let free = Arc::new(AtomicU32::new(0));
        let asked = free.clone();
        let hotkey = Hotkey::with(move || (asked.load(SeqCst) == 1).then(deaf).flatten());
        assert!(!hotkey.set(true));
        free.store(1, SeqCst);
        assert!(hotkey.set(true));
        hotkey.stop();
    }

    #[test]
    fn nothing_brings_it_back_once_stopped() {
        let (hotkey, starts) = hotkey();
        hotkey.set(true);
        hotkey.stop();
        assert!(hotkey.set(true));
        assert!(hotkey.switch.lock().unwrap().listener.is_none());
        assert_eq!(starts.load(SeqCst), 1);
    }
}
