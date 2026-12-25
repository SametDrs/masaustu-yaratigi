//! Looks for a new version once at every start, fetches it in the background and installs it as soon
//! as nobody would miss the app for a moment. Nothing that goes wrong here is told to the user.

use crate::app::Link;
use crate::hotkey::Hotkey;
use crate::settings::{Store, Tried};
use std::error::Error;
use std::future::Future;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{UpdaterBuilder, UpdaterExt};

/// How long a version is left alone after a try, in seconds.
const AGAIN: u64 = 24 * 60 * 60;
/// The longest it may take to hear of a new version, and to fetch it.
const LOOK: Duration = Duration::from_secs(30);
const FETCH: Duration = Duration::from_secs(30 * 60);
/// How often it is checked whether updating was switched off, or whether it can go on.
const POLL: Duration = Duration::from_millis(500);
/// The longest it may take to clear the tray and the windows away. That waits for the UI thread,
/// which may itself be waiting for us at the exit of the app.
const TIDY: Duration = Duration::from_secs(1);

// See `Veto`.
#[cfg(panic = "abort")]
compile_error!("an update could not be broken off any more");

/// Whether to try this version. If the last try had worked, it would not be offered any more; trying
/// at every start would then end and start the app forever. A clock that was set back only counts
/// once it is off by as much: it may have been wrong at the last try, and must not block the version
/// until it gets there again.
pub fn due(tried: Option<&Tried>, version: &str, now: u64) -> bool {
    tried.is_none_or(|tried| tried.version != version || now.abs_diff(tried.at) >= AGAIN)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Takes a thread of its own: it waits for the network and for the engine.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        if let Err(error) = run(&app) {
            eprintln!("update: {error}");
        }
    });
}

/// A debug build only looks where this variable says, which may be a server on this computer.
#[cfg(debug_assertions)]
fn builder(app: &AppHandle) -> Result<Option<UpdaterBuilder>, Box<dyn Error>> {
    let Ok(endpoint) = std::env::var("YARATIK_GUNCELLEME") else { return Ok(None) };
    Ok(Some(app.updater_builder().endpoints(vec![endpoint.parse()?])?))
}

/// Looks where `tauri.conf.json` says.
#[cfg(not(debug_assertions))]
fn builder(app: &AppHandle) -> Result<Option<UpdaterBuilder>, Box<dyn Error>> {
    Ok(Some(app.updater_builder()))
}

fn run(app: &AppHandle) -> Result<(), Box<dyn Error>> {
    let store = app.state::<Store>();
    let wanted = || store.with(|settings| settings.update);
    let Some(builder) = builder(app)? else { return Ok(()) };
    // Whether the engine has ended, and the version that is to come.
    let (left, version) = (Arc::new(AtomicBool::new(false)), Arc::new(OnceLock::<String>::new()));
    let (leaving, next, ending) = (left.clone(), version.clone(), app.clone());
    let updater = builder
        .timeout(LOOK)
        // Also for the package and wherever the server sends us.
        .configure_client(|client| client.https_only(!cfg!(debug_assertions)))
        // The package is on disk now, which took its time. Right after this the installer starts and
        // the process ends, without the exit handler.
        .on_before_exit(move || {
            if let Err(veto) = leave(&ending, next.get().map_or("", String::as_str)) {
                // Without the message of a panic.
                resume_unwind(Box::new(veto));
            }
            leaving.store(true, SeqCst);
        })
        .build()?;

    let Some(found) = while_on(wanted, async move { updater.check().await }) else { return Ok(()) };
    let Some(mut update) = found? else { return Ok(()) };
    if !due(store.get().tried.as_ref(), &update.version, now()) {
        return Ok(());
    }
    update.timeout = Some(FETCH);
    let source = update.clone();
    let fetch = async move { source.download(|_, _| {}, || {}).await };
    let Some(package) = while_on(wanted, fetch) else { return Ok(()) };
    let package = package?;
    let version = version.get_or_init(|| update.version.clone());

    let link = app.state::<Link>();
    let install = || unless_vetoed(|| update.install(&package));
    let Some(result) = when_idle(wanted, || link.idle(), install) else { return Ok(()) };
    if left.load(SeqCst) {
        // The installer did not start, but the engine has ended: only a new process has one.
        link.engine_gone();
        app.restart();
    }
    if let Err(Failed::Install(_)) = &result {
        // It did not even get as far as to note the try.
        let tried = Tried { version: version.clone(), at: now() };
        let _ = store.change(|settings| settings.tried = Some(tried), |_| {});
    }
    Ok(result?)
}

/// Asks again and again until it is `idle` and `act` gives something. `None` if updating gets
/// switched off meanwhile: then it is over until the next start, and nothing is kept for later.
fn when_idle<T>(
    wanted: impl Fn() -> bool,
    idle: impl Fn() -> bool,
    mut act: impl FnMut() -> Option<T>,
) -> Option<T> {
    while wanted() {
        if let Some(result) = idle().then(&mut act).flatten() {
            return Some(result);
        }
        std::thread::sleep(POLL);
    }
    None
}

/// Breaks an install off at its last moment. The updater asks nobody there, so this is thrown
/// through it, up to `unless_vetoed`.
#[derive(Debug, PartialEq)]
enum Veto {
    /// Something came up.
    Later,
    /// There is no use in trying again.
    Never(String),
}

/// Why nothing was installed.
#[derive(Debug)]
enum Failed {
    Veto(String),
    Install(tauri_plugin_updater::Error),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failed::Veto(reason) => f.write_str(reason),
            Failed::Install(error) => error.fmt(f),
        }
    }
}

impl Error for Failed {}

/// Ends the process if the install works. `None` if it was broken off for now.
fn unless_vetoed(
    install: impl FnOnce() -> tauri_plugin_updater::Result<()>,
) -> Option<Result<(), Failed>> {
    // Nothing of what `install` uses is used again after another panic.
    match catch_unwind(AssertUnwindSafe(install)) {
        Ok(result) => Some(result.map_err(Failed::Install)),
        Err(thrown) => match thrown.downcast::<Veto>() {
            Ok(veto) => match *veto {
                Veto::Later => None,
                Veto::Never(reason) => Some(Err(Failed::Veto(reason))),
            },
            Err(panic) => resume_unwind(panic),
        },
    }
}

/// The last step before the installer starts. If nothing came up since it was asked for, the engine
/// ends here, and until the process does nobody else may end it.
fn leave(app: &AppHandle, version: &str) -> Result<(), Veto> {
    let link = app.state::<Link>();
    if !link.close_door() {
        return Err(Veto::Never("the app is ending".into()));
    }
    let left = attempt(&app.state::<Store>(), version, now(), || link.leave());
    if !matches!(left, Ok(true)) {
        link.open_door();
        return Err(left.err().map_or(Veto::Later, Veto::Never));
    }
    app.state::<Hotkey>().stop();
    let (done, tidied) = mpsc::channel();
    let app = app.clone();
    std::thread::spawn(move || {
        app.cleanup_before_exit();
        let _ = done.send(());
    });
    let _ = tidied.recv_timeout(TIDY);
    Ok(())
}

/// Waits for an answer from the internet. `None` if updating is off or gets switched off meanwhile,
/// which also breaks the connection.
fn while_on<T: Send + 'static>(
    wanted: impl Fn() -> bool,
    request: impl Future<Output = T> + Send + 'static,
) -> Option<T> {
    if !wanted() {
        return None;
    }
    let (tx, rx) = mpsc::channel();
    let task = tauri::async_runtime::spawn(async move {
        let _ = tx.send(request.await);
    });
    loop {
        match rx.recv_timeout(POLL) {
            Ok(answer) => return Some(answer),
            Err(RecvTimeoutError::Timeout) if wanted() => {}
            Err(_) => {
                task.abort();
                return None;
            }
        }
    }
}

/// Notes the try and then asks to `leave`. Says whether the installer is to start; if not, there was
/// no try. Without the note on disk there is none either: see `due`.
fn attempt(
    store: &Store,
    version: &str,
    now: u64,
    leave: impl FnOnce() -> bool,
) -> Result<bool, String> {
    let mut before = None;
    let tried = Tried { version: version.into(), at: now };
    // The pages need not hear of it.
    let noted = store.change(|settings| before = settings.tried.replace(tried), |_| {});
    // Nobody can switch updating off between the look at it and the end of the engine.
    if noted.is_ok() && store.with(|settings| settings.update && leave()) {
        return Ok(true);
    }
    let undone = store.change(|settings| settings.tried = before, |_| {});
    noted.and(undone).map(|()| false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use std::cell::Cell;
    use std::path::PathBuf;

    const NOW: u64 = 1_800_000_000;

    fn tried(at: u64) -> Option<Tried> {
        Some(Tried { version: "0.5.0".into(), at })
    }

    #[test]
    fn a_version_is_tried_once_a_day() {
        assert!(due(None, "0.5.0", NOW));
        for (at, again) in [(NOW, false), (NOW - AGAIN + 1, false), (NOW - AGAIN, true), (0, true)] {
            assert_eq!(due(tried(at).as_ref(), "0.5.0", NOW), again, "{at}");
        }
        assert!(due(tried(NOW).as_ref(), "0.5.1", NOW));
    }

    #[test]
    fn a_clock_set_back_neither_lifts_nor_prolongs_the_wait_for_good() {
        assert!(!due(tried(NOW + 60).as_ref(), "0.5.0", NOW));
        assert!(!due(tried(NOW + AGAIN - 1).as_ref(), "0.5.0", NOW));
        assert!(due(tried(NOW + AGAIN).as_ref(), "0.5.0", NOW));
        assert!(due(tried(u64::MAX).as_ref(), "0.5.0", 0));
    }

    #[test]
    fn nothing_is_asked_while_off() {
        let asked = Arc::new(AtomicBool::new(false));
        let ask = asked.clone();
        assert_eq!(while_on(|| false, async move { ask.store(true, SeqCst) }), None);
        std::thread::sleep(Duration::from_millis(50));
        assert!(!asked.load(SeqCst));
        assert_eq!(while_on(|| true, async { 7 }), Some(7));
    }

    #[test]
    fn switching_off_breaks_a_request_off() {
        /// Tells when the request is dropped.
        struct Dropped(mpsc::Sender<()>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                let _ = self.0.send(());
            }
        }
        let (tx, dropped) = mpsc::channel();
        let request = Dropped(tx);
        let looks = Cell::new(0);
        let wanted = || looks.replace(looks.get() + 1) == 0;
        let hangs = async move {
            let _request = request;
            std::future::pending::<()>().await
        };
        assert_eq!(while_on(wanted, hangs), None);
        dropped.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    struct File(PathBuf);

    impl File {
        fn new(name: &str) -> Self {
            Self(std::env::temp_dir().join(format!("guncelleme-{name}-{}.json", std::process::id())))
        }
        fn store(&self) -> Store {
            Store::load(Some(self.0.clone()))
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn the_try_is_on_disk_before_the_install_starts() {
        let file = File::new("sira");
        let store = file.store();
        let leave = || {
            assert_eq!(file.store().get().tried, tried(NOW));
            true
        };
        assert_eq!(attempt(&store, "0.5.0", NOW, leave), Ok(true));
        // The next start leaves it alone.
        assert!(!due(file.store().get().tried.as_ref(), "0.5.0", NOW + 5));
    }

    #[test]
    fn it_waits_and_keeps_the_old_note_when_something_comes_up() {
        let file = File::new("bekle");
        let store = file.store();
        let old = Some(Tried { version: "0.4.9".into(), at: 5 });
        store.change(|settings| settings.tried = old.clone(), |_| {}).unwrap();
        // The engine says no, only after the note was written.
        let asked = Cell::new(false);
        let leave = || {
            asked.set(true);
            false
        };
        assert_eq!(attempt(&store, "0.5.0", NOW, leave), Ok(false));
        assert!(asked.get());
        assert_eq!(file.store().get().tried, old);
        // Switched off meanwhile: the engine is not even asked.
        store.change(|settings| settings.update = false, |_| {}).unwrap();
        assert_eq!(attempt(&store, "0.5.0", NOW, || panic!("left")), Ok(false));
        assert_eq!(file.store().get().tried, old);
    }

    #[test]
    fn without_a_note_there_is_no_install() {
        let store = Store::load(None);
        assert!(attempt(&store, "0.5.0", NOW, || panic!("left")).is_err());
        assert_eq!(store.get(), Settings::default());
    }

    #[test]
    fn switching_off_while_waiting_ends_the_wait() {
        let looks = Cell::new(0);
        let wanted = || looks.replace(looks.get() + 1) < 2;
        let idles = Cell::new(0);
        let idle = || idles.replace(idles.get() + 1) > 9;
        let install = || -> Option<()> { panic!("installed") };
        assert_eq!(when_idle(wanted, idle, install), None);
        assert_eq!(idles.get(), 2);
        // What is broken off is tried again.
        let mut tries = [None, Some(7)].into_iter();
        assert_eq!(when_idle(|| true, || true, || tries.next().unwrap()), Some(7));
    }

    #[test]
    fn a_veto_breaks_the_install_off_and_nothing_else_does() {
        let veto = |veto| unless_vetoed(|| resume_unwind(Box::new(veto)));
        assert!(veto(Veto::Later).is_none());
        let Some(Err(Failed::Veto(reason))) = veto(Veto::Never("olmaz".into())) else { panic!() };
        assert_eq!(reason, "olmaz");
        let failed = unless_vetoed(|| Err(tauri_plugin_updater::Error::EmptyEndpoints));
        assert!(matches!(failed, Some(Err(Failed::Install(_)))));
        let other = catch_unwind(|| unless_vetoed(|| resume_unwind(Box::new("başka"))));
        assert_eq!(*other.err().unwrap().downcast::<&str>().unwrap(), "başka");
    }

    #[test]
    fn only_a_package_signed_for_its_version_is_taken_and_only_over_https() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &config["plugins"]["updater"];
        assert_eq!(updater["endpoints"], serde_json::json!([
            "https://github.com/SametDrs/masaustu-yaratigi/releases/latest/download/latest.json"
        ]));
        assert_eq!(updater["requireSignedVersion"], true);
        assert_eq!(updater["windows"]["installMode"], "quiet");
        assert!(updater.get("dangerousInsecureTransportProtocol").is_none());
    }

    #[test]
    fn no_page_may_use_the_updater() {
        for text in [include_str!("../capabilities/default.json"), include_str!("../capabilities/settings.json")] {
            assert!(!text.contains("updater"));
        }
    }
}
