//! Connects the hook server, the state machine, the video and the overlay window.

use crate::event::Event;
use crate::media::{Media, Player, WindowsPlayer};
use crate::server;
use crate::state::{Stage, State, View};
use crate::window;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_notification::NotificationExt;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, IsWindow, SetWindowPos, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE,
};

const TICK: Duration = Duration::from_millis(250);
const CURSOR_POLL: Duration = Duration::from_millis(33);
/// How long fullscreen must hold, either way, before it counts.
const STABLE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    PauseVideo,
    ResumeVideo,
    MarkSeen,
}

/// `focused`: the window of the session in `next` is in the foreground.
pub fn actions(prev: &View, next: &View, focused: bool) -> Vec<Action> {
    let mut list = Vec::new();
    match (prev.stage == Stage::Pause, next.stage == Stage::Pause) {
        (false, true) => list.push(Action::PauseVideo),
        (true, false) => list.push(Action::ResumeVideo),
        _ => {}
    }
    if focused && next.stage != Stage::Calm {
        list.push(Action::MarkSeen);
    }
    list
}

pub fn visible(view: &View, fullscreen: bool) -> bool {
    !fullscreen || view.stage != Stage::Calm
}

/// The desktop as the engine sees it. These calls must return at once.
pub trait Desktop {
    fn foreground(&self) -> isize;
    fn fullscreen(&self) -> bool;
    fn alive(&self, window: isize) -> bool;
}

struct Windows;

impl Desktop for Windows {
    fn foreground(&self) -> isize {
        window::foreground()
    }
    fn fullscreen(&self) -> bool {
        window::fullscreen()
    }
    fn alive(&self, window: isize) -> bool {
        // SAFETY: any value is accepted.
        unsafe { IsWindow(Some(HWND(window as *mut _))).as_bool() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Payload {
    pub view: View,
    pub visible: bool,
}

#[derive(Debug, Default)]
pub struct Tick {
    pub video: Vec<Action>,
    /// Set when the page needs to hear about it.
    pub payload: Option<Payload>,
    /// An alert started: put the overlay back on top.
    pub raise: bool,
}

#[derive(Default)]
struct Terminal {
    pid: u32,
    window: Option<isize>,
}

pub struct Engine<D: Desktop> {
    desktop: D,
    state: State,
    terminals: HashMap<String, Terminal>,
    view: View,
    sent: Option<Payload>,
    ready: bool,
    fullscreen: Option<bool>,
    changing_since: Option<Instant>,
}

impl<D: Desktop> Engine<D> {
    pub fn new(desktop: D) -> Self {
        let state = State::new();
        let view = state.view(Instant::now());
        Self {
            desktop,
            state,
            terminals: HashMap::new(),
            view,
            sent: None,
            ready: false,
            fullscreen: None,
            changing_since: None,
        }
    }

    /// Returns the session and process whose window should be looked up.
    pub fn event(&mut self, event: Event, pid: Option<u32>, now: Instant) -> Option<(String, u32)> {
        let session = event.session.clone();
        let closed = event.kind == crate::event::Kind::Closed;
        self.state.apply(event, now);
        if closed {
            self.terminals.remove(&session);
            return None;
        }
        let pid = pid?;
        let terminal = self.terminals.entry(session.clone()).or_default();
        let known = terminal.window.is_some_and(|w| self.desktop.alive(w));
        if terminal.pid == pid && known {
            return None;
        }
        if terminal.pid != pid {
            *terminal = Terminal { pid, window: None };
        }
        Some((session, pid))
    }

    pub fn window(&mut self, session: &str, pid: u32, window: Option<isize>) {
        if let Some(terminal) = self.terminals.get_mut(session) {
            if terminal.pid == pid {
                terminal.window = window;
            }
        }
    }

    pub fn ready(&mut self) {
        self.ready = true;
        self.sent = None;
    }

    /// Silences the shown alert and returns the window to bring forward.
    pub fn clicked(&mut self) -> Option<isize> {
        let session = self.view.session.clone()?;
        self.state.seen(&session);
        let window = self.terminals.get(&session)?.window?;
        self.desktop.alive(window).then_some(window)
    }

    fn settled_fullscreen(&mut self, now: Instant) -> bool {
        let raw = self.desktop.fullscreen();
        let settled = *self.fullscreen.get_or_insert(raw);
        if raw == settled {
            self.changing_since = None;
        } else if now.duration_since(*self.changing_since.get_or_insert(now)) >= STABLE {
            self.fullscreen = Some(raw);
            self.changing_since = None;
            return raw;
        }
        settled
    }

    pub fn tick(&mut self, now: Instant) -> Tick {
        let front = self.desktop.foreground();
        let mut focused = Vec::new();
        for (session, terminal) in &self.terminals {
            // A dead handle never equals the foreground window.
            if front != 0 && terminal.window == Some(front) {
                focused.push(session.clone());
            }
        }
        // Every alert living in the focused window counts as seen, not only the shown one.
        for session in &focused {
            self.state.seen(session);
        }
        let next = self.state.view(now);
        let in_front = next.session.as_ref().is_some_and(|s| focused.contains(s));
        let video = actions(&self.view, &next, in_front);
        let raise = next.stage != Stage::Calm
            && (self.view.stage == Stage::Calm
                || self.view.session != next.session
                || self.view.mood != next.mood);
        let fullscreen = self.settled_fullscreen(now);
        let payload = Payload { visible: visible(&next, fullscreen), view: next.clone() };
        self.view = next;
        let payload = (self.ready && self.sent.as_ref() != Some(&payload)).then(|| {
            self.sent = Some(payload.clone());
            payload
        });
        Tick { video, payload, raise }
    }
}

pub enum Video {
    Pause,
    Resume,
    /// Resume, report back and end.
    Stop(Sender<()>),
}

/// One thread runs the media calls in order, so a late pause is always followed by its resume.
pub fn video_worker<P: Player>(player: impl FnOnce() -> P + Send + 'static) -> Sender<Video> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut media = Media::new(player());
        for command in rx {
            match command {
                Video::Pause => media.pause_all(),
                Video::Resume => media.resume(),
                Video::Stop(done) => {
                    media.resume();
                    let _ = done.send(());
                    return;
                }
            }
        }
    });
    tx
}

fn stop_video(video: &Sender<Video>) {
    let (done, wait) = mpsc::channel();
    if video.send(Video::Stop(done)).is_ok() {
        let _ = wait.recv_timeout(Duration::from_secs(3));
    }
}

/// The mascot's rectangle in physical pixels.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Rect {
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

enum Message {
    Event(Event, Option<u32>),
    Window(String, u32, Option<isize>),
    Ready,
    Clicked,
    Shutdown(Sender<()>),
}

/// What the commands and the exit handler reach.
pub struct Link {
    engine: Sender<Message>,
    hitbox: Arc<Mutex<Option<Rect>>>,
    leaving: AtomicBool,
}

#[tauri::command]
pub fn ready(link: tauri::State<'_, Link>) {
    let _ = link.engine.send(Message::Ready);
}

#[tauri::command]
pub fn clicked(link: tauri::State<'_, Link>) {
    let _ = link.engine.send(Message::Clicked);
}

#[tauri::command]
pub fn hitbox(rect: Option<Rect>, link: tauri::State<'_, Link>) {
    *link.hitbox.lock().unwrap_or_else(PoisonError::into_inner) = rect;
}

/// Resumes the paused video before the process ends.
pub fn shutdown(app: &AppHandle) {
    let Some(link) = app.try_state::<Link>() else { return };
    if link.leaving.swap(true, SeqCst) {
        return;
    }
    let (done, wait) = mpsc::channel();
    if link.engine.send(Message::Shutdown(done)).is_ok() {
        let _ = wait.recv_timeout(Duration::from_secs(4));
    }
}

fn run_engine(app: AppHandle, overlay: isize, rx: Receiver<Message>, tx: Sender<Message>) {
    let mut engine = Engine::new(Windows);
    let video = video_worker(WindowsPlayer::default);
    let mut due = Instant::now();
    loop {
        match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(Message::Event(event, pid)) => {
                if let Some((session, pid)) = engine.event(event, pid, Instant::now()) {
                    let tx = tx.clone();
                    // Walking the processes takes a while.
                    std::thread::spawn(move || {
                        let found = window::window_of(pid);
                        let _ = tx.send(Message::Window(session, pid, found));
                    });
                }
            }
            Ok(Message::Window(session, pid, found)) => engine.window(&session, pid, found),
            Ok(Message::Ready) => {
                engine.ready();
                due = Instant::now();
            }
            Ok(Message::Clicked) => {
                if let Some(target) = engine.clicked() {
                    // Restoring a hung window can block.
                    std::thread::spawn(move || window::focus(target));
                }
                due = Instant::now();
            }
            Ok(Message::Shutdown(done)) => {
                stop_video(&video);
                let _ = done.send(());
                return;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        let now = Instant::now();
        if now < due {
            continue;
        }
        due = now + TICK;
        let tick = engine.tick(now);
        for action in tick.video {
            // `MarkSeen` is already applied by the tick itself.
            let _ = match action {
                Action::PauseVideo => video.send(Video::Pause),
                Action::ResumeVideo => video.send(Video::Resume),
                Action::MarkSeen => Ok(()),
            };
        }
        if tick.raise {
            raise(overlay);
        }
        if let Some(payload) = tick.payload {
            let _ = app.emit("view", payload);
        }
    }
}

/// Back to the top of the topmost windows, without taking focus.
fn raise(overlay: isize) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    // SAFETY: fails harmlessly on a stale handle.
    let _ = unsafe { SetWindowPos(HWND(overlay as *mut _), Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
}

/// The overlay takes clicks only while the cursor is on the mascot.
fn follow_cursor(overlay: WebviewWindow, hitbox: Arc<Mutex<Option<Rect>>>) {
    let mut inside = false;
    loop {
        std::thread::sleep(CURSOR_POLL);
        let rect = *hitbox.lock().unwrap_or_else(PoisonError::into_inner);
        let mut point = POINT::default();
        // The overlay sits at the origin of the primary monitor, so screen and window agree.
        // SAFETY: `point` is a valid out parameter.
        let now = rect.is_some_and(|rect| {
            unsafe { GetCursorPos(&mut point) }.is_ok() && rect.contains(point.x, point.y)
        });
        if now != inside && overlay.set_ignore_cursor_events(!now).is_ok() {
            inside = now;
        }
    }
}

fn port() -> u16 {
    #[cfg(debug_assertions)]
    if let Some(port) = std::env::var("YARATIK_PORT").ok().and_then(|v| v.parse().ok()) {
        return port;
    }
    server::PORT
}

fn listen(app: AppHandle, engine: Sender<Message>) {
    let port = port();
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);
    tauri::async_runtime::spawn(async move {
        while let Some((event, pid)) = rx.recv().await {
            let _ = engine.send(Message::Event(event, pid));
        }
    });
    tauri::async_runtime::spawn(async move {
        if let Err(error) = server::serve(port, tx).await {
            eprintln!("port {port}: {error}");
            let _ = app
                .notification()
                .builder()
                .title("Masaüstü Yaratığı")
                .body(format!("{port} numaralı port kullanılamıyor, uygulama kapanıyor."))
                .show();
            // The notification is sent in the background.
            std::thread::sleep(Duration::from_secs(1));
            app.exit(1);
        }
    });
}

fn tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // Enabled once the hook installer exists.
    let install = MenuItem::with_id(app, "install", "Hook'ları kur", false, None::<&str>)?;
    let remove = MenuItem::with_id(app, "remove", "Hook'ları kaldır", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Çık", true, None::<&str>)?;
    let icon = app.default_window_icon().ok_or("app icon is missing")?;
    TrayIconBuilder::new()
        .icon(icon.clone())
        .tooltip("Masaüstü Yaratığı")
        .menu(&Menu::with_items(app, &[&install, &remove, &quit])?)
        .on_menu_event(|app, event| {
            if event.id() == "quit" {
                app.exit(0);
            }
        })
        .build(app)?;
    Ok(())
}

pub fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let overlay = app.get_webview_window("main").ok_or("window `main` is missing")?;
    let monitor = overlay.primary_monitor()?.ok_or("no primary monitor")?;
    overlay.set_position(*monitor.position())?;
    overlay.set_size(*monitor.size())?;
    overlay.set_ignore_cursor_events(true)?;
    overlay.show()?;
    tray(app)?;

    let handle = overlay.hwnd()?.0 as isize;
    let (tx, rx) = mpsc::channel();
    let hitbox = Arc::new(Mutex::new(None));
    app.manage(Link { engine: tx.clone(), hitbox: hitbox.clone(), leaving: AtomicBool::new(false) });
    std::thread::spawn(move || follow_cursor(overlay, hitbox));
    let (emitter, events) = (app.handle().clone(), tx.clone());
    std::thread::spawn(move || run_engine(emitter, handle, rx, events));
    listen(app.handle().clone(), tx);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{Agent, Kind};
    use crate::state::Mood;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    fn view(stage: Stage) -> View {
        View { agent: Agent::Claude, mood: Mood::Wait, stage, text: String::new(), session: Some("a".into()) }
    }

    #[test]
    fn pause_stage_pauses_once() {
        let (center, pause) = (view(Stage::Center), view(Stage::Pause));
        assert_eq!(actions(&center, &pause, false), [Action::PauseVideo]);
        assert_eq!(actions(&pause, &pause, false), []);
    }

    #[test]
    fn leaving_pause_resumes() {
        for stage in [Stage::Calm, Stage::Bubble, Stage::Center] {
            assert_eq!(actions(&view(Stage::Pause), &view(stage), false), [Action::ResumeVideo]);
        }
    }

    #[test]
    fn focused_alert_is_marked_seen() {
        for stage in [Stage::Bubble, Stage::Center] {
            assert_eq!(actions(&view(stage), &view(stage), true), [Action::MarkSeen]);
        }
        assert_eq!(actions(&view(Stage::Calm), &view(Stage::Calm), true), []);
    }

    #[test]
    fn fullscreen_hides_only_calm() {
        assert!(!visible(&view(Stage::Calm), true));
        for stage in [Stage::Bubble, Stage::Center, Stage::Pause] {
            assert!(visible(&view(stage), true));
        }
        assert!(visible(&view(Stage::Calm), false));
    }

    #[derive(Default, Clone)]
    struct Fake {
        front: Rc<Cell<isize>>,
        full: Rc<Cell<bool>>,
        dead: Rc<RefCell<Vec<isize>>>,
    }

    impl Desktop for Fake {
        fn foreground(&self) -> isize {
            self.front.get()
        }
        fn fullscreen(&self) -> bool {
            self.full.get()
        }
        fn alive(&self, window: isize) -> bool {
            !self.dead.borrow().contains(&window)
        }
    }

    fn event(session: &str, kind: Kind) -> Event {
        Event { agent: Agent::Claude, session: session.into(), project: "p".into(), kind }
    }
    fn waiting() -> Kind {
        Kind::Waiting { tool: "Bash".into(), input: serde_json::Value::Null }
    }
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// An engine with each session waiting in its window.
    fn engine(sessions: &[(&str, u32, isize)], t: Instant) -> (Engine<Fake>, Fake) {
        let fake = Fake::default();
        let mut engine = Engine::new(fake.clone());
        for &(id, pid, window) in sessions {
            assert_eq!(engine.event(event(id, waiting()), Some(pid), t), Some((id.into(), pid)));
            engine.window(id, pid, Some(window));
        }
        (engine, fake)
    }

    #[test]
    fn first_state_waits_for_ready_then_only_changes() {
        let t = Instant::now();
        let (mut e, _) = engine(&[], t);
        assert!(e.tick(t).payload.is_none());
        e.ready();
        assert!(e.tick(t).payload.is_some());
        assert!(e.tick(t).payload.is_none());
        e.event(event("a", waiting()), None, t);
        assert_eq!(e.tick(t).payload.unwrap().view.stage, Stage::Bubble);
        e.ready(); // the page reloaded
        assert!(e.tick(t).payload.is_some());
    }

    #[test]
    fn one_window_marks_all_its_sessions() {
        let t = Instant::now();
        let (mut e, fake) = engine(&[("a", 1, 10), ("b", 2, 10), ("c", 3, 30)], t);
        fake.front.set(10);
        e.ready();
        let shown = e.tick(t).payload.unwrap().view;
        assert_eq!((shown.session.as_deref(), shown.stage), (Some("c"), Stage::Bubble));
        fake.front.set(30);
        let after = e.tick(t + ms(250)).payload.unwrap().view;
        assert_eq!(after.stage, Stage::Calm);
        fake.front.set(0);
        assert_eq!(e.tick(t + Duration::from_secs(90)).video, []);
    }

    #[test]
    fn window_is_looked_up_again_only_when_needed() {
        let t = Instant::now();
        let (mut e, fake) = engine(&[("a", 1, 10)], t);
        assert_eq!(e.event(event("a", waiting()), Some(1), t), None);
        assert_eq!(e.event(event("a", waiting()), Some(2), t), Some(("a".into(), 2)));
        e.window("a", 1, Some(99)); // late answer for the old process
        e.window("a", 2, Some(20));
        e.tick(t);
        assert_eq!(e.clicked(), Some(20));
        fake.dead.borrow_mut().push(20);
        assert_eq!(e.clicked(), None);
        assert_eq!(e.event(event("a", waiting()), Some(2), t), Some(("a".into(), 2)));
    }

    #[test]
    fn click_without_window_only_silences() {
        let t = Instant::now();
        let (mut e, _) = engine(&[], t);
        e.event(event("a", waiting()), None, t);
        e.tick(t);
        assert_eq!(e.clicked(), None);
        e.ready();
        assert_eq!(e.tick(t).payload.unwrap().view.stage, Stage::Calm);
    }

    #[test]
    fn video_resumes_however_the_alert_ends() {
        let ends = [None, Some(Kind::Interrupted), Some(Kind::Closed), Some(Kind::Working)];
        for end in ends {
            let t = Instant::now();
            let (mut e, _) = engine(&[("a", 1, 10)], t);
            let late = t + Duration::from_secs(60);
            assert_eq!(e.tick(late).video, [Action::PauseVideo]);
            match end {
                None => drop(e.clicked()),
                Some(Kind::Working) => {
                    let answer = Kind::ToolDone { tool: "Bash".into(), input: serde_json::Value::Null };
                    e.event(event("a", answer), Some(1), late);
                }
                Some(kind) => drop(e.event(event("a", kind), Some(1), late)),
            }
            assert_eq!(e.tick(late).video, [Action::ResumeVideo]);
        }
    }

    #[test]
    fn fullscreen_needs_to_be_stable_but_alerts_do_not_wait() {
        let t = Instant::now();
        let (mut e, fake) = engine(&[], t);
        e.ready();
        assert!(e.tick(t).payload.unwrap().visible);
        fake.full.set(true);
        assert!(e.tick(t + ms(250)).payload.is_none());
        assert!(e.tick(t + ms(500)).payload.is_none());
        assert!(!e.tick(t + ms(750)).payload.unwrap().visible);
        e.event(event("a", waiting()), None, t + ms(800));
        let tick = e.tick(t + ms(800));
        assert!(tick.payload.unwrap().visible && tick.raise);
        assert!(!e.tick(t + ms(1000)).raise);
        // A short blink out of fullscreen changes nothing.
        e.event(event("a", Kind::Closed), None, t + ms(1100));
        fake.full.set(false);
        assert!(!e.tick(t + ms(1100)).payload.unwrap().visible);
        fake.full.set(true);
        assert!(e.tick(t + ms(1350)).payload.is_none());
    }

    #[derive(Default)]
    struct Speaker {
        playing: std::sync::atomic::AtomicBool,
    }

    impl Player for Arc<Speaker> {
        fn playing(&self) -> Vec<String> {
            std::thread::sleep(ms(100)); // a slow WinRT call
            if self.playing.load(SeqCst) { vec!["v".into()] } else { Vec::new() }
        }
        fn pause(&self, _: &str) -> bool {
            self.playing.store(false, SeqCst);
            true
        }
        fn play(&self, _: &str) -> bool {
            self.playing.store(true, SeqCst);
            true
        }
    }

    #[test]
    fn slow_pause_cannot_outlast_a_newer_resume() {
        let speaker = Arc::new(Speaker::default());
        speaker.playing.store(true, SeqCst);
        let shared = speaker.clone();
        let video = video_worker(move || shared);
        video.send(Video::Pause).unwrap();
        video.send(Video::Resume).unwrap();
        stop_video(&video);
        assert!(speaker.playing.load(SeqCst));
    }

    #[test]
    fn exit_resumes_the_video() {
        let speaker = Arc::new(Speaker::default());
        speaker.playing.store(true, SeqCst);
        let shared = speaker.clone();
        let video = video_worker(move || shared);
        video.send(Video::Pause).unwrap();
        stop_video(&video);
        assert!(speaker.playing.load(SeqCst));
    }

    #[test]
    fn cursor_inside_hitbox() {
        let rect = Rect { x: 10, y: 20, width: 5, height: 5 };
        assert!(rect.contains(10, 20) && rect.contains(14, 24));
        assert!(!rect.contains(15, 20) && !rect.contains(10, 19));
    }
}
