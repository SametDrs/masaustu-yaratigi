//! Looks for a new version once at every start, fetches it in the background and installs it as soon
//! as nobody would miss the app for a moment. Nothing that goes wrong here is told to the user.

use crate::app::{self, Link};
use crate::panel;
use crate::settings::{Store, Tried};
use std::error::Error;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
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
    let left = Arc::new(AtomicBool::new(false));
    let (leaving, ending) = (left.clone(), app.clone());
    let updater = builder
        .timeout(LOOK)
        // Also for the package and wherever the server sends us.
        .configure_client(|client| client.https_only(!cfg!(debug_assertions)))
        // The process ends right after, without the exit handler.
        .on_before_exit(move || {
            leaving.store(true, SeqCst);
            app::shutdown(&ending);
            ending.cleanup_before_exit();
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

    // The quick checks come last, so that they are still true when it goes on.
    let clear = || app.state::<Link>().idle() && !panel::is_open(app) && wanted();
    let result = loop {
        // Ends the process if it works.
        let install = || Ok(update.install(&package)?);
        if let Some(result) = attempt(&store, &update.version, now(), clear, install) {
            break result;
        }
        std::thread::sleep(POLL);
    };
    if left.load(SeqCst) {
        // The installer did not start, but the engine has ended: only a new process has one.
        app.restart();
    }
    result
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

/// Installs if everything is `clear`; `None` means to ask again later. The try is noted before, and
/// without that note there is none: see `due`.
fn attempt(
    store: &Store,
    version: &str,
    now: u64,
    clear: impl Fn() -> bool,
    install: impl FnOnce() -> Result<(), Box<dyn Error>>,
) -> Option<Result<(), Box<dyn Error>>> {
    if !clear() {
        return None;
    }
    let mut before = None;
    let tried = Tried { version: version.into(), at: now };
    // The pages need not hear of it.
    let noted = store.change(|settings| before = settings.tried.replace(tried), |_| {});
    // Writing the note took its time.
    if noted.is_ok() && clear() {
        return Some(install());
    }
    let undone = store.change(|settings| settings.tried = before, |_| {});
    match noted {
        Ok(()) => undone.err().map(|error| Err(error.into())),
        Err(error) => Some(Err(error.into())),
    }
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
        let install = || {
            assert_eq!(file.store().get().tried, tried(NOW));
            Err("olmadı".into())
        };
        let result = attempt(&store, "0.5.0", NOW, || true, install);
        assert_eq!(result.unwrap().unwrap_err().to_string(), "olmadı");
        // The next start leaves it alone.
        assert!(!due(file.store().get().tried.as_ref(), "0.5.0", NOW + 5));
    }

    #[test]
    fn it_waits_and_keeps_the_old_note_when_something_comes_up() {
        let file = File::new("bekle");
        let store = file.store();
        let old = Some(Tried { version: "0.4.9".into(), at: 5 });
        store.change(|settings| settings.tried = old.clone(), |_| {}).unwrap();
        // At once, and only after the note was written.
        for free in [0, 1] {
            let looks = Cell::new(0);
            let clear = || looks.replace(looks.get() + 1) < free;
            assert!(attempt(&store, "0.5.0", NOW, clear, || panic!("installed")).is_none());
            assert_eq!(looks.get(), free + 1);
            assert_eq!(file.store().get().tried, old);
        }
    }

    #[test]
    fn without_a_note_there_is_no_install() {
        let store = Store::load(None);
        let result = attempt(&store, "0.5.0", NOW, || true, || panic!("installed"));
        assert!(result.unwrap().is_err());
        assert_eq!(store.get(), Settings::default());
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
