//! The global shortcut Ctrl+Alt+Y, on a thread of its own with its message loop.

use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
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

pub struct Hotkey {
    pressed: Arc<dyn Fn() + Send + Sync>,
    /// While the shortcut is registered.
    listener: Mutex<Option<Listener>>,
}

impl Hotkey {
    pub fn new(pressed: impl Fn() + Send + Sync + 'static) -> Self {
        Self { pressed: Arc::new(pressed), listener: Mutex::new(None) }
    }

    /// Switches the shortcut on or off; asking again for "on" retries a registration that failed.
    /// Returns `false` only if it is to be on and another program has it.
    pub fn set(&self, on: bool) -> bool {
        let mut listener = self.listener.lock().unwrap_or_else(PoisonError::into_inner);
        if !on {
            if let Some(Listener { thread, handle }) = listener.take() {
                // SAFETY: no pointers. The thread has a message queue since before it answered.
                if unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok() {
                    let _ = handle.join();
                }
            }
            return true;
        }
        if listener.is_none() {
            *listener = listen(self.pressed.clone());
        }
        listener.is_some()
    }
}

fn listen(pressed: Arc<dyn Fn() + Send + Sync>) -> Option<Listener> {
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
