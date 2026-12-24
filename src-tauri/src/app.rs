//! Connects the hook server, the state machine, the video and the overlay window.

use crate::event::{Event, Kind};
use crate::install;
use crate::media::{Media, Player, WindowsPlayer};
use crate::server;
use crate::state::{Mood, Stage, State, View};
use crate::window::{self, Life};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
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
/// How long a new alert waits for the window lookup that may show the user is already there.
const HOLD: Duration = Duration::from_secs(1);
/// Pause between lookups for a session whose window was not found.
const RETRY: Duration = Duration::from_secs(5);
/// How often a paused video is checked for being restarted by the user.
const WATCH: Duration = Duration::from_millis(250);
/// The same, until the player reports the pause.
const WATCH_CLOSELY: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    PauseVideo,
    ResumeVideo,
    MarkSeen,
}

/// Whether the video stays paused for this view. A finished turn never touches it.
fn pauses(view: &View) -> bool {
    view.mood == Mood::Wait && matches!(view.stage, Stage::Pause | Stage::Sulk)
}

/// `focused`: the window of the session in `next` is in the foreground.
pub fn actions(prev: &View, next: &View, focused: bool) -> Vec<Action> {
    let mut list = Vec::new();
    match (pauses(prev), pauses(next)) {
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
    fn life(&self, pid: u32) -> Life;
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
    fn life(&self, pid: u32) -> Life {
        window::life(pid)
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
    /// An alert started or moved to its next stage: put the overlay back on top.
    pub raise: bool,
}

/// The agent process of a session and the window it runs in.
#[derive(Default)]
struct Terminal {
    pid: u32,
    /// Creation time of the process, if known.
    created: Option<u64>,
    window: Option<isize>,
    /// The foreground window when the last prompt was submitted, or 0.
    front: isize,
    /// When the last lookup was asked for.
    asked: Option<Instant>,
    /// Numbers of the first and the newest lookup for this process.
    first: u64,
    newest: u64,
    /// The newest lookup is not answered yet, so `window` may be out of date.
    pending: bool,
}

impl Terminal {
    fn asked_within(&self, time: Duration, now: Instant) -> bool {
        self.asked.is_some_and(|asked| now.saturating_duration_since(asked) < time)
    }

    /// Whether an alert raised at `since` should wait for the lookup. Older alerts are already
    /// shown and must not blink.
    fn holds(&self, since: Instant, now: Instant) -> bool {
        self.pending && self.asked_within(HOLD, now) && self.asked.is_some_and(|a| since >= a)
    }
}

pub struct Engine<D: Desktop> {
    desktop: D,
    state: State,
    terminals: HashMap<String, Terminal>,
    /// Counts lookups.
    lookups: u64,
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
            lookups: 0,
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
        let closed = event.kind == Kind::Closed;
        let submitted = event.kind == Kind::Working;
        self.state.apply(event, now);
        if closed {
            self.terminals.remove(&session);
            return None;
        }
        let pid = pid?;
        let created = match self.desktop.life(pid) {
            Life::Running(created) => Some(created),
            Life::Gone | Life::Unknown => None,
        };
        let terminal = self.terminals.entry(session.clone()).or_default();
        if terminal.pid != pid || (created.is_some() && terminal.created != created) {
            *terminal = Terminal { pid, created, first: self.lookups + 1, ..Terminal::default() };
        }
        if submitted {
            terminal.front = self.desktop.foreground();
        }
        let recent = terminal.asked_within(RETRY, now);
        let needed = match terminal.window {
            // The prompt was typed into the session's window, so this corrects a wrong guess.
            _ if submitted => true,
            _ if terminal.pending && recent => false,
            Some(window) => !self.desktop.alive(window),
            None => !recent,
        };
        if !needed {
            return None;
        }
        self.lookups += 1;
        terminal.newest = self.lookups;
        terminal.pending = true;
        terminal.asked = Some(now);
        Some((session, pid))
    }

    /// The windows a lookup should choose first, if they belong to the session's process.
    pub fn preferred(&self, session: &str) -> [isize; 2] {
        self.terminals.get(session).map_or([0; 2], |t| [t.front, t.window.unwrap_or(0)])
    }

    /// The number of the newest lookup for the session, to be given back with its answer.
    pub fn lookup(&self, session: &str) -> u64 {
        self.terminals.get(session).map_or(0, |t| t.newest)
    }

    /// The answer to a lookup. A late one is still useful, but the newest is yet to come.
    pub fn window(&mut self, session: &str, lookup: u64, window: Option<isize>) {
        if let Some(terminal) = self.terminals.get_mut(session).filter(|t| lookup >= t.first) {
            if lookup == terminal.newest {
                terminal.pending = false;
            }
            let keep = window.is_none() && terminal.window.is_some_and(|w| self.desktop.alive(w));
            if !keep {
                terminal.window = window;
            }
        }
    }

    /// Drops sessions whose process ended without a `SessionEnd`: nobody can answer them. What
    /// they finished is still worth telling, unless their window was closed too.
    fn drop_dead(&mut self) {
        let Self { desktop, state, terminals, .. } = self;
        terminals.retain(|session, terminal| {
            let window = terminal.window.is_some_and(|w| desktop.alive(w));
            let gone = match desktop.life(terminal.pid) {
                Life::Gone => true,
                Life::Running(created) => terminal.created.is_some_and(|c| c != created),
                Life::Unknown => terminal.window.is_some() && !window,
            };
            let closed = terminal.window.is_some() && !window && !terminal.pending;
            let keep = !gone || (!closed && state.untold(session));
            if !keep {
                state.remove(session);
            }
            keep
        });
    }

    pub fn ready(&mut self) {
        self.ready = true;
        self.sent = None;
    }

    /// Silences the clicked session and returns the window to bring forward. The view may have
    /// moved on since the page drew it.
    pub fn clicked(&mut self, session: &str) -> Option<isize> {
        self.state.seen(session);
        let window = self.terminals.get(session)?.window?;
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
        self.drop_dead();
        let front = self.desktop.foreground();
        let mut focused = Vec::new();
        for (session, terminal) in &self.terminals {
            // A dead handle never equals the foreground window. While a lookup runs, the window may
            // be a wrong guess, and that must not silence anything.
            if front != 0 && terminal.window == Some(front) && !terminal.pending {
                focused.push(session.clone());
            }
        }
        // Every alert living in the focused window counts as seen, not only the shown one.
        for session in &focused {
            self.state.seen(session);
        }
        let next = self.state.view_holding(now, |session, since| {
            self.terminals.get(session).is_some_and(|t| t.holds(since, now))
        });
        let in_front = next.session.as_ref().is_some_and(|s| focused.contains(s));
        let video = actions(&self.view, &next, in_front);
        let raise = next.stage != Stage::Calm
            && (self.view.stage, self.view.alert) != (next.stage, next.alert);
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
        loop {
            let command = if media.holding() {
                let close = media.settling(Instant::now());
                rx.recv_timeout(if close { WATCH_CLOSELY } else { WATCH })
            } else {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match command {
                Ok(Video::Pause) => media.pause_all(),
                Ok(Video::Resume) => media.resume(),
                Ok(Video::Stop(done)) => {
                    media.resume();
                    let _ = done.send(());
                    return;
                }
                Err(RecvTimeoutError::Timeout) => media.watch(Instant::now()),
                Err(RecvTimeoutError::Disconnected) => {
                    media.resume();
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
    Window(String, u64, Option<isize>),
    Ready,
    Clicked(String),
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
pub fn clicked(session: String, link: tauri::State<'_, Link>) {
    let _ = link.engine.send(Message::Clicked(session));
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

struct Lookup {
    session: String,
    pid: u32,
    number: u64,
    prefer: [isize; 2],
}

/// Walking the processes takes a while, so one thread does it for all sessions, in order.
fn lookup_worker(engine: Sender<Message>) -> Sender<Lookup> {
    let (tx, rx) = mpsc::channel::<Lookup>();
    std::thread::spawn(move || {
        for Lookup { session, pid, number, prefer } in rx {
            let found = window::window_of(pid, &prefer);
            if engine.send(Message::Window(session, number, found)).is_err() {
                return;
            }
        }
    });
    tx
}

fn run_engine(app: AppHandle, overlay: isize, rx: Receiver<Message>, tx: Sender<Message>) {
    let mut engine = Engine::new(Windows);
    let video = video_worker(WindowsPlayer::default);
    let lookups = lookup_worker(tx);
    let mut due = Instant::now();
    loop {
        match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(Message::Event(event, pid)) => {
                if let Some((session, pid)) = engine.event(event, pid, Instant::now()) {
                    let prefer = engine.preferred(&session);
                    let number = engine.lookup(&session);
                    let _ = lookups.send(Lookup { session, pid, number, prefer });
                }
            }
            Ok(Message::Window(session, number, found)) => engine.window(&session, number, found),
            Ok(Message::Ready) => {
                engine.ready();
                due = Instant::now();
            }
            Ok(Message::Clicked(session)) => {
                if let Some(target) = engine.clicked(&session) {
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
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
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
            notify(&app, format!("{port} numaralı port kullanılamıyor, uygulama kapanıyor."));
            // The notification is sent in the background.
            std::thread::sleep(Duration::from_secs(1));
            app.exit(1);
        }
    });
}

fn notify(app: &AppHandle, body: String) {
    let _ = app.notification().builder().title("Masaüstü Yaratığı").body(body).show();
}

/// Installs or removes the hooks in the user's Claude Code settings and tells how it went.
fn hooks(app: AppHandle, add: bool) {
    // File work stays off the UI thread.
    std::thread::spawn(move || {
        let change = if add { install::add_hooks } else { install::remove_hooks };
        let result = std::env::var_os("USERPROFILE")
            .ok_or_else(|| "Kullanıcı klasörü bulunamadı.".to_string())
            .and_then(|home| {
                let path = std::path::Path::new(&home).join(".claude").join("settings.json");
                install::update_file(&path, change)
            });
        let body = match result {
            Ok(true) if add => "Hook'lar kuruldu.".into(),
            Ok(true) => "Hook'lar kaldırıldı.".into(),
            Ok(false) if add => "Hook'lar zaten kurulu.".into(),
            Ok(false) => "Kaldırılacak hook yok.".into(),
            Err(error) => format!("settings.json değiştirilmedi. {error}"),
        };
        notify(&app, body);
    });
}

fn tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let install = MenuItem::with_id(app, "install", "Hook'ları kur", true, None::<&str>)?;
    let remove = MenuItem::with_id(app, "remove", "Hook'ları kaldır", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Çık", true, None::<&str>)?;
    let icon = app.default_window_icon().ok_or("app icon is missing")?;
    TrayIconBuilder::new()
        .icon(icon.clone())
        .tooltip("Masaüstü Yaratığı")
        .menu(&Menu::with_items(app, &[&install, &remove, &quit])?)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "install" => hooks(app.clone(), true),
            "remove" => hooks(app.clone(), false),
            "quit" => app.exit(0),
            _ => {}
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
    use crate::event::Agent;
    use crate::media::Playback;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    fn view(stage: Stage) -> View {
        View { agent: Agent::Claude, mood: Mood::Wait, stage, text: String::new(), session: Some("a".into()), alert: 1 }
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
        /// Processes that are not simply running since time 1.
        lives: Rc<RefCell<HashMap<u32, Life>>>,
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
        fn life(&self, pid: u32) -> Life {
            self.lives.borrow().get(&pid).copied().unwrap_or(Life::Running(1))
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

    /// Answers the newest lookup of the session.
    fn found(engine: &mut Engine<Fake>, session: &str, window: Option<isize>) {
        engine.window(session, engine.lookup(session), window);
    }

    /// An engine with each session waiting in its window.
    fn engine(sessions: &[(&str, u32, isize)], t: Instant) -> (Engine<Fake>, Fake) {
        let fake = Fake::default();
        let mut engine = Engine::new(fake.clone());
        for &(id, pid, window) in sessions {
            assert_eq!(engine.event(event(id, waiting()), Some(pid), t), Some((id.into(), pid)));
            found(&mut engine, id, Some(window));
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
        let old = e.lookup("a");
        assert_eq!(e.event(event("a", waiting()), Some(1), t), None);
        assert_eq!(e.event(event("a", waiting()), Some(2), t), Some(("a".into(), 2)));
        found(&mut e, "a", Some(20));
        e.window("a", old, Some(99)); // late answer for the old process
        e.tick(t);
        assert_eq!(e.clicked("a"), Some(20));
        fake.dead.borrow_mut().push(20);
        assert_eq!(e.clicked("a"), None);
        assert_eq!(e.event(event("a", waiting()), Some(2), t), Some(("a".into(), 2)));
    }

    #[test]
    fn prompt_corrects_the_window() {
        let t = Instant::now();
        let (mut e, fake) = engine(&[("a", 1, 10)], t);
        fake.front.set(11);
        assert_eq!(e.event(event("a", Kind::Working), Some(1), t), Some(("a".into(), 1)));
        assert_eq!(e.preferred("a"), [11, 10]);
        found(&mut e, "a", None); // a failed lookup keeps what is known
        assert_eq!(e.clicked("a"), Some(10));
        found(&mut e, "a", Some(11));
        assert_eq!(e.clicked("a"), Some(11));
    }

    #[test]
    fn new_alert_waits_for_the_window() {
        let t = Instant::now();
        let fake = Fake::default();
        let mut e = Engine::new(fake.clone());
        e.ready();
        fake.front.set(10);
        e.event(event("a", waiting()), Some(1), t);
        let tick = e.tick(t);
        assert_eq!((tick.payload.unwrap().view.stage, tick.raise), (Stage::Calm, false));
        found(&mut e, "a", Some(10));
        let tick = e.tick(t + ms(250));
        assert_eq!((tick.payload.unwrap().view.stage, tick.raise), (Stage::Calm, false));

        // An answer that never comes delays the alert, and does not lose it.
        e.event(event("b", waiting()), Some(2), t);
        assert_eq!(e.tick(t + ms(900)).payload, None);
        assert_eq!(e.tick(t + HOLD).payload.unwrap().view.session.as_deref(), Some("b"));
    }

    #[test]
    fn missing_window_is_not_looked_up_on_every_event() {
        let t = Instant::now();
        let mut e = Engine::new(Fake::default());
        let ask = |e: &mut Engine<Fake>, at| {
            e.event(event("a", waiting()), Some(1), t + at).is_some()
        };
        assert!(ask(&mut e, ms(0)));
        assert!(!ask(&mut e, ms(10))); // still running
        found(&mut e, "a", None);
        assert!(!ask(&mut e, ms(20)));
        e.tick(t + ms(250));
        // The alert that is already up does not blink while the lookup is repeated.
        assert!(ask(&mut e, RETRY));
        let tick = e.tick(t + RETRY);
        assert_eq!((e.view.stage, tick.raise), (Stage::Bubble, false));
    }

    #[test]
    fn dead_process_ends_its_session() {
        // Ended, or its id given to a later process.
        for life in [Life::Gone, Life::Running(2)] {
            let t = Instant::now();
            let (mut e, fake) = engine(&[("a", 1, 10)], t);
            let late = t + Duration::from_secs(60);
            assert_eq!(e.tick(late).video, [Action::PauseVideo]);
            fake.lives.borrow_mut().insert(1, life);
            assert_eq!(e.tick(late).video, [Action::ResumeVideo]);
            assert_eq!(e.view.session, None);
            assert!(e.terminals.is_empty());
        }
    }

    #[test]
    fn closed_window_alone_does_not_end_a_running_session() {
        let t = Instant::now();
        let (mut e, fake) = engine(&[("a", 1, 10)], t);
        fake.dead.borrow_mut().push(10);
        e.tick(t);
        assert_eq!(e.view.stage, Stage::Bubble);
        // If Windows will not tell about the process, the window decides.
        fake.lives.borrow_mut().insert(1, Life::Unknown);
        e.tick(t);
        assert_eq!(e.view.session, None);
    }

    #[test]
    fn finished_turn_outlives_its_process_while_the_window_is_open() {
        let t = Instant::now();
        let (mut e, fake) = engine(&[("a", 1, 10)], t);
        e.event(event("a", Kind::Done { background: false }), Some(1), t);
        fake.lives.borrow_mut().insert(1, Life::Gone);
        e.tick(t);
        assert_eq!((e.view.mood, e.view.stage), (Mood::Done, Stage::Bubble));
        fake.dead.borrow_mut().push(10);
        e.tick(t);
        assert_eq!(e.view.session, None);
    }

    #[test]
    fn finished_turn_is_told_even_if_the_process_ends_before_its_window_is_found() {
        // The late answer may name the window or, with the process gone, nothing.
        for window in [None, Some(10)] {
            let t = Instant::now();
            let fake = Fake::default();
            let mut e = Engine::new(fake.clone());
            e.event(event("a", Kind::Done { background: false }), Some(1), t);
            fake.lives.borrow_mut().insert(1, Life::Gone);
            e.tick(t);
            found(&mut e, "a", window);
            e.tick(t + ms(250));
            assert_eq!((e.view.mood, e.view.stage), (Mood::Done, Stage::Bubble));
            assert_eq!(e.clicked("a"), window);
            e.tick(t + ms(500));
            assert!(e.terminals.is_empty() && !e.state.untold("a"));
        }
    }

    #[test]
    fn unanswered_request_ends_with_its_process_even_without_a_window() {
        let t = Instant::now();
        let fake = Fake::default();
        let mut e = Engine::new(fake.clone());
        e.event(event("a", waiting()), Some(1), t);
        fake.lives.borrow_mut().insert(1, Life::Gone);
        e.tick(t);
        assert!(e.terminals.is_empty() && e.view.session.is_none());
    }

    #[test]
    fn finished_turn_is_forgotten_once_seen_and_its_process_is_gone() {
        let t = Instant::now();
        let (mut e, fake) = engine(&[("a", 1, 10)], t);
        e.event(event("a", Kind::Done { background: false }), Some(1), t);
        fake.front.set(10);
        e.tick(t);
        assert_eq!(e.terminals.len(), 1); // seen, but the process still runs
        fake.lives.borrow_mut().insert(1, Life::Gone);
        e.tick(t);
        assert!(e.terminals.is_empty());
    }

    #[test]
    fn late_answer_does_not_end_the_wait_for_a_newer_one() {
        let t = Instant::now();
        let fake = Fake::default();
        let mut e = Engine::new(fake.clone());
        fake.front.set(20);
        e.event(event("a", Kind::Working), Some(1), t);
        let slow = e.lookup("a");
        let later = t + RETRY;
        assert!(e.event(event("a", Kind::Working), Some(1), later).is_some());
        e.event(event("a", waiting()), Some(1), later);
        e.window("a", slow, Some(10));
        assert_eq!(e.terminals["a"].window, Some(10));
        e.tick(later + ms(250));
        assert_eq!(e.view.stage, Stage::Calm);
        // The newer answer shows that the user is already there.
        found(&mut e, "a", Some(20));
        let tick = e.tick(later + ms(500));
        assert_eq!((e.view.stage, tick.raise), (Stage::Calm, false));
        fake.front.set(0);
        e.tick(later + HOLD * 2);
        assert_eq!(e.view.stage, Stage::Calm);
    }

    #[test]
    fn window_in_doubt_does_not_silence_an_alert() {
        let t = Instant::now();
        let (mut e, fake) = engine(&[("a", 1, 10)], t);
        // The prompt was typed into window 20, and window 10 only guessed.
        fake.front.set(20);
        e.event(event("a", Kind::Working), Some(1), t);
        e.event(event("a", waiting()), Some(1), t);
        fake.front.set(10);
        e.tick(t + ms(250));
        found(&mut e, "a", Some(20));
        e.tick(t + ms(500));
        assert_eq!(e.view.stage, Stage::Bubble);
        fake.front.set(20);
        e.tick(t + ms(750));
        assert_eq!(e.view.stage, Stage::Calm);
    }

    #[test]
    fn click_goes_to_the_clicked_session() {
        let t = Instant::now();
        let (mut e, _) = engine(&[("a", 1, 10)], t);
        e.event(event("a", Kind::Done { background: false }), Some(1), t);
        e.tick(t);
        assert_eq!(e.view.session.as_deref(), Some("a"));
        // Another session takes the view before the click arrives.
        e.event(event("b", waiting()), Some(2), t);
        found(&mut e, "b", Some(20));
        e.tick(t);
        assert_eq!(e.clicked("a"), Some(10));
        e.tick(t);
        assert_eq!((e.view.session.as_deref(), e.view.stage), (Some("b"), Stage::Bubble));
    }

    #[test]
    fn every_stage_raises_the_overlay_once() {
        let t = Instant::now();
        let (mut e, _) = engine(&[("a", 1, 10)], t);
        for seconds in [0, 10, 15, 20, 30, 40] {
            let at = t + Duration::from_secs(seconds);
            assert!(e.tick(at).raise);
            assert!(!e.tick(at + ms(250)).raise);
        }
    }

    #[test]
    fn click_without_window_only_silences() {
        let t = Instant::now();
        let (mut e, _) = engine(&[], t);
        e.event(event("a", waiting()), None, t);
        e.tick(t);
        assert_eq!(e.clicked("a"), None);
        e.ready();
        assert_eq!(e.tick(t).payload.unwrap().view.stage, Stage::Calm);
    }

    #[test]
    fn video_pauses_once_and_stays_paused_until_seen_at_sulk() {
        let t = Instant::now();
        let (mut e, _) = engine(&[("a", 1, 10)], t);
        for quarter in 0..240 {
            let expected: &[Action] = if quarter == 120 { &[Action::PauseVideo] } else { &[] };
            assert_eq!(e.tick(t + ms(quarter * 250)).video, expected, "at {quarter} / 4 s");
        }
        assert_eq!((e.view.stage, pauses(&e.view)), (Stage::Sulk, true));
        e.clicked("a");
        assert_eq!(e.tick(t + ms(60_000)).video, [Action::ResumeVideo]);
        assert_eq!(e.view.stage, Stage::Calm);
        assert_eq!(e.tick(t + ms(60_250)).video, []);
    }

    #[test]
    fn finished_or_failed_turn_never_touches_the_video() {
        for kind in [Kind::Done { background: false }, Kind::Failed] {
            let t = Instant::now();
            let (mut e, _) = engine(&[], t);
            e.event(event("a", kind), None, t);
            for quarter in 0..240 {
                assert_eq!(e.tick(t + ms(quarter * 250)).video, []);
            }
            assert_eq!((e.view.mood, e.view.stage), (Mood::Done, Stage::Sulk));
            e.clicked("a");
            assert_eq!(e.tick(t + ms(60_000)).video, []);
        }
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
                None => drop(e.clicked("a")),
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
        type Session = ();
        fn playing(&self) -> Vec<()> {
            std::thread::sleep(ms(100)); // a slow WinRT call
            if self.playing.load(SeqCst) { vec![()] } else { Vec::new() }
        }
        fn playback(&self, _: &()) -> Playback {
            if self.playing.load(SeqCst) { Playback::Playing } else { Playback::Paused }
        }
        fn pause(&self, _: &()) -> bool {
            self.playing.store(false, SeqCst);
            true
        }
        fn play(&self, _: &()) -> bool {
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
    fn video_the_user_restarted_is_let_go() {
        let speaker = Arc::new(Speaker::default());
        speaker.playing.store(true, SeqCst);
        let shared = speaker.clone();
        let video = video_worker(move || shared);
        video.send(Video::Pause).unwrap();
        std::thread::sleep(WATCH * 3);
        speaker.playing.store(true, SeqCst);
        std::thread::sleep(WATCH * 3);
        speaker.playing.store(false, SeqCst); // the user pauses it
        stop_video(&video);
        assert!(!speaker.playing.load(SeqCst));
    }

    #[test]
    fn video_restarted_right_after_the_pause_is_let_go() {
        let speaker = Arc::new(Speaker::default());
        speaker.playing.store(true, SeqCst);
        let shared = speaker.clone();
        let video = video_worker(move || shared);
        video.send(Video::Pause).unwrap();
        while speaker.playing.load(SeqCst) {
            std::thread::sleep(ms(5));
        }
        std::thread::sleep(ms(120)); // sooner than the usual watch would notice the pause
        speaker.playing.store(true, SeqCst);
        std::thread::sleep(WATCH * 2);
        speaker.playing.store(false, SeqCst); // the user pauses it
        stop_video(&video);
        assert!(!speaker.playing.load(SeqCst));
    }

    #[test]
    fn cursor_inside_hitbox() {
        let rect = Rect { x: 10, y: 20, width: 5, height: 5 };
        assert!(rect.contains(10, 20) && rect.contains(14, 24));
        assert!(!rect.contains(15, 20) && !rect.contains(10, 19));
    }
}
