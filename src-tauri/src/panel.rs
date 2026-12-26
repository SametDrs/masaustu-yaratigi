//! The settings window and the commands behind it. The creature uses a few of them too.

use crate::agy::{self, Part, Status};
use crate::app::Link;
use crate::event::Agent;
use crate::hotkey::Hotkey;
use crate::install::{self, Health, Hooks};
use crate::mascot::{self, Added, Draft, Picture};
use crate::server::Heard;
use crate::settings::{screen_name, Home, Patience, Range, Settings, Store, HELPER_LIMITS};
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::ipc::Response;
use tauri::webview::Color;
use tauri::{AppHandle, Emitter, Manager, State, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use windows::core::w;
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const LABEL: &str = "settings";

/// Stands for a settings window that was asked for and is not there yet.
struct Opening;

/// How many there are.
static OPENING: AtomicUsize = AtomicUsize::new(0);

impl Opening {
    fn new() -> Self {
        OPENING.fetch_add(1, SeqCst);
        Self
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        OPENING.fetch_sub(1, SeqCst);
    }
}

/// Also while the window is still being made.
pub fn is_open(app: &AppHandle) -> bool {
    // In this order: when the one ends, the other is already true.
    OPENING.load(SeqCst) > 0 || app.get_webview_window(LABEL).is_some()
}

#[derive(Serialize)]
pub struct Panel {
    settings: Settings,
    /// The name of the Claude mascot from a folder, if there is one.
    own: Option<&'static str>,
    added: Vec<Added>,
    /// `false` if the shortcut is on but another program has it.
    shortcut_free: bool,
    /// Of the app.
    version: String,
}

/// What the settings window may change. Whatever is left out stays.
#[derive(Deserialize)]
pub struct Change {
    mascot: Option<String>,
    sound: Option<bool>,
    volume: Option<u8>,
    pause: Option<bool>,
    patience: Option<Patience>,
    helpers: Option<u8>,
    shortcut: Option<bool>,
    linger: Option<bool>,
    update: Option<bool>,
    /// The inner `None` turns the range off.
    #[serde(default, deserialize_with = "given")]
    range: Option<Option<Range>>,
}

/// Keeps a `null` that was sent apart from a field left out.
fn given<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Option<Range>>, D::Error> {
    Option::deserialize(value).map(Some)
}

/// Opens the settings window, or brings it forward.
pub fn open(app: AppHandle) {
    let opening = Opening::new();
    // Building a window inside an event handler would block on Windows.
    std::thread::spawn(move || {
        let _opening = opening;
        // A second click must not build a second window.
        static BUSY: Mutex<()> = Mutex::new(());
        let _busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        let result = match app.get_webview_window(LABEL) {
            Some(window) => {
                window.unminimize().and_then(|()| window.show()).and_then(|()| window.set_focus())
            }
            None => build(&app),
        };
        if let Err(error) = result {
            eprintln!("settings window: {error}");
        }
    });
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let dark = app
        .get_webview_window("main")
        .and_then(|overlay| overlay.theme().ok())
        .is_some_and(|theme| theme == Theme::Dark);
    // The page's own background, so opening does not flash.
    let background = if dark { Color(0x1f, 0x1d, 0x24, 255) } else { Color(0xf6, 0xf1, 0xe8, 255) };
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("ayarlar.html".into()))
        .title("Yaratık ayarları")
        .inner_size(460.0, 560.0)
        .min_inner_size(380.0, 360.0)
        .maximizable(false)
        .background_color(background)
        .center()
        .focused(true)
        .build()?;
    let app = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            *lock(&app.state()) = Draft::default();
        }
    });
    window.set_focus()
}

/// The settings as both pages see them: with the mascot that is really shown.
fn shown(app: &AppHandle, settings: &Settings) -> Settings {
    for_pages(settings, mascot::resolve(app, settings.mascot.as_deref()))
}

/// Without what the app only notes for itself.
fn for_pages(settings: &Settings, mascot: String) -> Settings {
    Settings { mascot: Some(mascot), met: None, tried: None, ..settings.clone() }
}

/// Tells both pages and the engine.
fn tell(app: &AppHandle, settings: &Settings) {
    app.state::<Link>().settings(settings);
    app.state::<Hotkey>().set(settings.shortcut);
    let _ = app.emit("settings", shown(app, settings));
}

fn change(app: &AppHandle, edit: impl FnOnce(&mut Settings)) -> Result<(), String> {
    app.state::<Store>().change(edit, |settings| tell(app, settings))
}

fn lock<'a>(draft: &'a State<'_, Mutex<Draft>>) -> std::sync::MutexGuard<'a, Draft> {
    draft.lock().unwrap_or_else(PoisonError::into_inner)
}

// `async` keeps the file work of the commands below off the UI thread.

/// The creature's page listens now: it gets the settings first, then what to show.
#[tauri::command(async)]
pub fn ready(app: AppHandle, store: State<'_, Store>, link: State<'_, Link>) {
    store.with(|settings| tell(&app, settings));
    link.ready();
}

/// Empty if the built-in picture is to be used.
#[tauri::command(async)]
pub fn custom_mascot(app: AppHandle, mascot: &str, mood: &str) -> Response {
    Response::new(Picture::pack(mascot::picture(&app, mascot, mood)))
}

/// The creature was clicked under the balloon that says nothing is linked.
#[tauri::command]
pub fn meet(app: AppHandle, link: State<'_, Link>) {
    link.met();
    open(app);
}

/// Where the creature was dropped, and on which monitor: `None` for the primary.
#[tauri::command(async)]
pub fn set_home(app: AppHandle, home: Home, screen: Option<String>) -> Result<(), String> {
    if !home.valid() {
        return Err("Geçersiz konum.".into());
    }
    if screen.as_deref().is_some_and(|name| !screen_name(name)) {
        return Err("Geçersiz ekran.".into());
    }
    change(&app, |settings| (settings.home, settings.screen) = (Some(home), screen))
}

#[tauri::command(async)]
pub fn reset_home(app: AppHandle) -> Result<(), String> {
    change(&app, |settings| (settings.home, settings.screen) = (None, None))
}

#[tauri::command(async)]
pub fn panel(app: AppHandle, store: State<'_, Store>) -> Panel {
    // Also tries again, in case the other program has let go.
    let (settings, shortcut_free) = store.with(|settings| {
        (settings.clone(), app.state::<Hotkey>().set(settings.shortcut))
    });
    Panel {
        shortcut_free,
        version: version(&app),
        settings: shown(&app, &settings),
        own: mascot::own_name(&app),
        added: mascot::added_root(&app).map(|root| mascot::list(&root)).unwrap_or_default(),
    }
}

pub fn version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

fn check_helpers(limit: Option<u8>) -> Result<(), String> {
    match limit {
        Some(limit) if !HELPER_LIMITS.contains(&limit) => Err("Geçersiz yavru sayısı.".into()),
        _ => Ok(()),
    }
}

#[tauri::command(async)]
pub fn change_settings(app: AppHandle, to: Change) -> Result<(), String> {
    if to.volume.is_some_and(|volume| volume > 100) {
        return Err("Geçersiz ses düzeyi.".into());
    }
    if to.mascot.as_deref().is_some_and(|id| !mascot::exists(&app, id)) {
        return Err("Bu maskot bulunamadı.".into());
    }
    if to.range.flatten().is_some_and(|range| !range.valid()) {
        return Err("Geçersiz hareket alanı.".into());
    }
    check_helpers(to.helpers)?;
    change(&app, |settings| {
        settings.helpers = to.helpers.unwrap_or(settings.helpers);
        settings.shortcut = to.shortcut.unwrap_or(settings.shortcut);
        settings.linger = to.linger.unwrap_or(settings.linger);
        settings.update = to.update.unwrap_or(settings.update);
        settings.range = to.range.unwrap_or(settings.range);
        settings.mascot = to.mascot.or(settings.mascot.take());
        settings.sound = to.sound.unwrap_or(settings.sound);
        settings.volume = to.volume.unwrap_or(settings.volume);
        settings.pause = to.pause.unwrap_or(settings.pause);
        settings.patience = to.patience.unwrap_or(settings.patience);
    })
}

/// Lets the user pick a picture for the draft and returns its name without the extension, or
/// `None` if the dialog was cancelled. The page never sees or names a path.
#[tauri::command(async)]
pub fn pick_picture(
    window: WebviewWindow,
    slot: &str,
    draft: State<'_, Mutex<Draft>>,
) -> Result<Option<String>, String> {
    let slot = Draft::slot(slot)?;
    // The dialog needs a thread that has not been set up for anything else.
    let dialog = std::thread::spawn(move || {
        rfd::FileDialog::new()
            .set_parent(&window)
            .set_title("Maskot görseli seç")
            .add_filter("Görseller (SVG, PNG, WebP)", &["svg", "png", "webp"])
            .pick_file()
    });
    let Some(path) = dialog.join().map_err(|_| "Dosya seçme penceresi açılamadı.")? else {
        return Ok(None);
    };
    let picture = mascot::read(&path)?;
    lock(&draft).put(slot, Some(picture));
    Ok(Some(path.file_stem().unwrap_or_default().to_string_lossy().into_owned()))
}

#[tauri::command(async)]
pub fn draft_picture(slot: &str, draft: State<'_, Mutex<Draft>>) -> Response {
    let picture = lock(&draft).get(slot);
    Response::new(Picture::pack(picture))
}

/// Forgets the picture for `slot`, or the whole draft.
#[tauri::command(async)]
pub fn clear_draft(slot: Option<&str>, draft: State<'_, Mutex<Draft>>) -> Result<(), String> {
    match slot {
        Some(slot) => lock(&draft).put(Draft::slot(slot)?, None),
        None => *lock(&draft) = Draft::default(),
    }
    Ok(())
}

/// Turns the draft into a mascot and shows it.
#[tauri::command(async)]
pub fn add_mascot(app: AppHandle, name: &str, draft: State<'_, Mutex<Draft>>) -> Result<(), String> {
    let root = mascot::added_root(&app)?;
    let id = mascot::add(&root, name, &lock(&draft))?;
    if let Err(error) = change(&app, |settings| settings.mascot = Some(id.clone())) {
        // The draft stays for another try, which makes its own folder.
        let _ = mascot::remove(&root, &id);
        return Err(error);
    }
    *lock(&draft) = Draft::default();
    Ok(())
}

#[tauri::command(async)]
pub fn remove_mascot(app: AppHandle, id: &str) -> Result<(), String> {
    mascot::remove(&mascot::added_root(&app)?, id)?;
    // Without its folder it no longer counts as chosen, which the pages need to hear.
    change(&app, |settings| settings.mascot = settings.mascot.take().filter(|chosen| chosen != id))
}

#[tauri::command(async)]
pub fn hook_status(link: State<'_, Link>) -> Result<Health, String> {
    let health = install::settings_status()?;
    if health.hooks == Hooks::Installed {
        link.linked();
    }
    Ok(health)
}

#[tauri::command(async)]
pub fn set_hooks(add: bool, link: State<'_, Link>) -> Result<(), String> {
    install::update_settings(add)?;
    if add {
        link.linked();
    }
    Ok(())
}

/// Whole seconds since the last event of each source, `None` if there was none since the start.
#[derive(Serialize)]
pub struct LastEvents {
    claude: Option<u64>,
    agy: Option<u64>,
}

/// `None` while the window is minimized, which its page cannot tell.
#[tauri::command(async)]
pub fn last_events(window: WebviewWindow, heard: State<'_, Arc<Heard>>) -> Option<LastEvents> {
    let seen = !window.is_minimized().unwrap_or(false);
    seen.then(|| LastEvents { claude: heard.ago(Agent::Claude), agy: heard.ago(Agent::Agy) })
}

fn agy_part(approvals: bool) -> Part {
    if approvals { Part::Approvals } else { Part::Hooks }
}

/// The link to Antigravity, or that of the approvals in its CLI.
#[tauri::command(async)]
pub fn agy_status(approvals: bool, link: State<'_, Link>) -> Result<Status, String> {
    let status = agy::status(agy_part(approvals))?;
    if !approvals && status == Status::Installed {
        link.linked();
    }
    Ok(status)
}

#[tauri::command(async)]
pub fn set_agy(approvals: bool, add: bool, link: State<'_, Link>) -> Result<(), String> {
    let change = if add { agy::add } else { agy::remove };
    change(agy_part(approvals))?;
    // The approvals can only be added where the hooks are.
    if add {
        link.linked();
    }
    Ok(())
}

/// Plays every stage on the creature.
#[tauri::command]
pub fn demo(link: State<'_, Link>) {
    link.demo();
}

/// Opens the page with the releases in the user's browser.
#[tauri::command(async)]
pub fn open_releases() -> Result<(), String> {
    // Programs that open links may need COM, so this takes a thread not set up for anything else.
    let opened = std::thread::spawn(|| {
        let mut what = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // The thread ends right after, and the page tells of a failure itself.
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("open"),
            lpFile: w!("https://github.com/SametDrs/masaustu-yaratigi/releases"),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: the size is right and the strings are terminated constants. COM is only left if it
        // was entered.
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let opened = ShellExecuteExW(&mut what).is_ok();
            if com.is_ok() {
                CoUninitialize();
            }
            opened
        }
    });
    match opened.join() {
        Ok(true) => Ok(()),
        _ => Err("Sürümler sayfası tarayıcıda açılamadı.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Tried;

    #[test]
    fn only_an_offered_helper_limit_is_accepted() {
        let check = |text: &str| check_helpers(serde_json::from_str::<Change>(text).unwrap().helpers);
        for text in ["{}", r#"{"helpers": 0}"#, r#"{"helpers": 8}"#, r#"{"helpers": 255}"#] {
            assert_eq!(check(text), Ok(()), "{text}");
        }
        assert_eq!(check(r#"{"helpers": 3}"#), Err("Geçersiz yavru sayısı.".into()));
    }

    #[test]
    fn the_window_counts_as_open_from_the_moment_it_is_asked_for() {
        assert_eq!(OPENING.load(SeqCst), 0);
        let (first, second) = (Opening::new(), Opening::new());
        drop(first);
        assert_eq!(OPENING.load(SeqCst), 1);
        // Also if the thread that makes it breaks down.
        let failed = std::thread::spawn(move || {
            let _opening = second;
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(failed.join().is_err());
        assert_eq!(OPENING.load(SeqCst), 0);
    }

    #[test]
    fn the_pages_do_not_get_what_the_app_notes_for_itself() {
        let settings = Settings {
            met: Some("0.0.1".into()),
            tried: Some(Tried { version: "0.0.2".into(), at: 7 }),
            update: false,
            ..Settings::default()
        };
        let sent = serde_json::to_value(for_pages(&settings, "pitir".into())).unwrap();
        assert!(sent.get("met").is_none() && sent.get("tried").is_none());
        assert_eq!((&sent["mascot"], &sent["update"]), (&"pitir".into(), &false.into()));
    }

    #[test]
    fn a_range_left_out_differs_from_one_set_to_null() {
        let range = |text: &str| serde_json::from_str::<Change>(text).unwrap().range;
        assert_eq!(range("{}"), None);
        assert_eq!(range(r#"{"range": null}"#), Some(None));
        assert_eq!(range(r#"{"range": {"start": 5, "end": 50}}"#), Some(Some(Range { start: 5, end: 50 })));
    }
}
