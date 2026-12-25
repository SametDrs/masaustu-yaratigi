//! Adds the app's hooks to Claude Code's `settings.json` and takes them out again. Everything else
//! in the file is kept, and the file is backed up before it changes.

use crate::server;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// The events the app listens to, each with its matcher.
const EVENTS: [(&str, Option<&str>); 11] = [
    ("UserPromptSubmit", None),
    ("PermissionRequest", None),
    ("PreToolUse", Some("AskUserQuestion")),
    ("PostToolUse", None),
    ("PostToolUseFailure", None),
    ("Stop", None),
    ("StopFailure", None),
    ("Interrupt", None),
    ("SessionEnd", None),
    ("SubagentStart", None),
    ("SubagentStop", None),
];

/// Claude Code has no `http` hooks for this event, so a command starts the app.
const START: &str = "SessionStart";
/// What that command passes to the app.
pub const START_ARG: &str = "--baslat";

/// `exe`: where the app is. Returns `json` unchanged if every hook is already there.
pub fn add_hooks(json: &str, exe: &Path) -> Result<String, String> {
    rewrite(json, |root| add(root, exe))
}

/// Returns `json` unchanged if none of our hooks is there.
pub fn remove_hooks(json: &str, exe: &Path) -> Result<String, String> {
    rewrite(json, |root| remove(root, exe))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Hooks {
    Installed,
    Missing,
    /// Some are missing, or the one that starts the app names another path.
    Partial,
}

/// How much of what `add_hooks` would add is already in `json`.
pub fn status(json: &str, exe: &Path) -> Result<Hooks, String> {
    Ok(if add_hooks(json, exe)? == json {
        Hooks::Installed
    } else if remove_hooks(json, exe)? == json {
        Hooks::Missing
    } else {
        Hooks::Partial
    })
}

fn url() -> String {
    format!("http://127.0.0.1:{}/claude", server::PORT)
}

fn is_ours(hook: &Value) -> bool {
    hook.get("url").and_then(Value::as_str) == Some(url().as_str())
}

/// Our command hook, wherever the app was when the hook was added.
fn is_start(hook: &Value, exe: &Path) -> bool {
    let name = |path: &Path| path.file_name().map(|name| name.to_ascii_lowercase());
    let command = hook.get("command").and_then(Value::as_str);
    let args = hook.get("args").and_then(Value::as_array);
    command.is_some_and(|command| name(Path::new(command)) == name(exe))
        && args.is_some_and(|args| args.iter().any(|arg| arg == START_ARG))
}

pub(crate) fn rewrite(
    json: &str,
    edit: impl FnOnce(&mut Map<String, Value>) -> Result<(), String>,
) -> Result<String, String> {
    let text = json.strip_prefix('\u{feff}').unwrap_or(json);
    let before: Value = if text.trim().is_empty() {
        Value::Object(Map::new())
    } else {
        serde_json::from_str(text).map_err(|e| format!("Dosya geçerli bir JSON değil ({e})."))?
    };
    let mut after = before.clone();
    edit(after.as_object_mut().ok_or("Dosyanın kökü bir nesne değil.")?)?;
    if after == before {
        return Ok(json.to_string());
    }
    let mut out = serde_json::to_string_pretty(&after).map_err(|e| e.to_string())?;
    if text.len() < json.len() {
        out.insert(0, '\u{feff}');
    }
    if text.is_empty() || text.ends_with('\n') {
        out.push('\n');
    }
    if text.contains("\r\n") {
        out = out.replace('\n', "\r\n");
    }
    Ok(out)
}

/// Refuses a file whose hooks are not shaped as expected, rather than overwriting them.
fn check(root: &Map<String, Value>) -> Result<(), String> {
    let Some(hooks) = root.get("hooks") else { return Ok(()) };
    let hooks = hooks.as_object().ok_or("\"hooks\" bir nesne değil.")?;
    let mut events = EVENTS.iter().map(|(event, _)| *event).chain([START]);
    match events.find(|event| hooks.get(*event).is_some_and(|v| !v.is_array())) {
        Some(event) => Err(format!("\"hooks.{event}\" bir liste değil.")),
        None => Ok(()),
    }
}

fn add(root: &mut Map<String, Value>, exe: &Path) -> Result<(), String> {
    check(root)?;
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or("\"hooks\" bir nesne değil.")?;
    for (event, matcher) in EVENTS {
        let groups = hooks.entry(event).or_insert_with(|| json!([]));
        let groups = groups.as_array_mut().ok_or("Hook listesi bir liste değil.")?;
        let present = groups.iter().any(|group| {
            group.get("hooks").and_then(Value::as_array).is_some_and(|l| l.iter().any(is_ours))
        });
        if present {
            continue;
        }
        let mut group = Map::new();
        if let Some(matcher) = matcher {
            group.insert("matcher".into(), matcher.into());
        }
        group.insert("hooks".into(), json!([{ "type": "http", "url": url(), "timeout": 2 }]));
        groups.push(group.into());
    }
    add_start(hooks, exe)
}

/// A hook of ours that names another path is pointed at `exe` instead of getting a second one.
fn add_start(hooks: &mut Map<String, Value>, exe: &Path) -> Result<(), String> {
    let command = exe.to_str().ok_or("Uygulamanın yolu okunamadı.")?;
    let groups = hooks.entry(START).or_insert_with(|| json!([]));
    let groups = groups.as_array_mut().ok_or("Hook listesi bir liste değil.")?;
    let lists = groups.iter_mut().filter_map(|group| group.get_mut("hooks")?.as_array_mut());
    let mut present = false;
    for hook in lists.flatten().filter(|hook| is_start(hook, exe)) {
        hook["command"] = command.into();
        present = true;
    }
    if !present {
        groups.push(json!({
            "matcher": "startup|resume",
            "hooks": [{ "type": "command", "command": command, "args": [START_ARG], "timeout": 5 }],
        }));
    }
    Ok(())
}

/// Also drops whatever is left empty by taking our hooks out. `retain` keeps the key order.
fn remove(root: &mut Map<String, Value>, exe: &Path) -> Result<(), String> {
    check(root)?;
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else { return Ok(()) };
    let mut removed_any = false;
    hooks.retain(|_, groups| {
        let Some(groups) = groups.as_array_mut() else { return true };
        let mut removed = false;
        groups.retain_mut(|group| {
            let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let count = list.len();
            list.retain(|hook| !is_ours(hook) && !is_start(hook, exe));
            let cut = list.len() < count;
            removed |= cut;
            !(cut && list.is_empty())
        });
        removed_any |= removed;
        !(removed && groups.is_empty())
    });
    if removed_any && hooks.is_empty() {
        root.retain(|key, _| key != "hooks");
    }
    Ok(())
}

/// The user's Claude Code settings and the path of this app.
fn places() -> Result<(PathBuf, PathBuf), String> {
    let home = std::env::var_os("USERPROFILE").ok_or("Kullanıcı klasörü bulunamadı.")?;
    let exe = std::env::current_exe().map_err(|e| format!("Uygulamanın yolu bulunamadı ({e})."))?;
    Ok((Path::new(&home).join(".claude").join("settings.json"), exe))
}

/// What the tray, the settings window and the command line do: adds our hooks to the user's Claude
/// Code settings, or takes them out. Returns whether the file was written.
pub fn update_settings(add: bool) -> Result<bool, String> {
    let (path, exe) = places()?;
    let change = if add { add_hooks } else { remove_hooks };
    update_file(&path, |json| change(json, &exe))
}

/// The state of our hooks in the user's Claude Code settings.
pub fn settings_status() -> Result<Hooks, String> {
    let (path, exe) = places()?;
    status(read(&path)?.as_deref().unwrap_or(""), &exe)
}

/// `None` if there is no such file.
pub(crate) fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Dosya okunamadı ({error}).")),
    }
}

/// Applies `change` to the file at `path`; a missing file counts as empty. Returns whether the file
/// was written. An existing file is first copied next to itself, and on any error it stays as it was.
/// So does one that another program changed meanwhile.
pub fn update_file(
    path: &Path,
    change: impl Fn(&str) -> Result<String, String>,
) -> Result<bool, String> {
    // One change at a time: the menu can be clicked again while one is running.
    static BUSY: Mutex<()> = Mutex::new(());
    let _busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);

    // Replacing a link would turn it into a plain file, so write to what it points at.
    let path = if path.is_symlink() {
        fs::canonicalize(path).map_err(|e| format!("Bağlantı çözülemedi ({e})."))?
    } else {
        path.to_path_buf()
    };
    let old = read(&path)?;
    let new = change(old.as_deref().unwrap_or(""))?;
    if new == old.as_deref().unwrap_or("") {
        return Ok(false);
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("Klasör oluşturulamadı ({e})."))?;
    }
    if let Some(old) = &old {
        backup(&path, old, &stamp()).map_err(|e| format!("Yedek alınamadı ({e})."))?;
    }
    let unchanged = || read(&path).is_ok_and(|now| now == old);
    let replaced = replace_if(&path, &new, unchanged);
    if !replaced.map_err(|e| format!("Dosya yazılamadı ({e})."))? {
        return Err("Dosya bu sırada başka bir program tarafından değiştirildi, üzerine \
                    yazılmadı. Yeniden dene."
            .into());
    }
    Ok(true)
}

fn stamp() -> String {
    // SAFETY: takes no arguments and cannot fail.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Writes a new file; removes it again if that fails halfway. Never overwrites.
fn create(path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = File::create_new(path)?;
    let written = file.write_all(text.as_bytes()).and_then(|()| file.sync_all());
    drop(file);
    if written.is_err() {
        let _ = fs::remove_file(path);
    }
    written
}

/// Two backups in the same second get a number, so neither is lost.
fn backup(path: &Path, text: &str, stamp: &str) -> std::io::Result<()> {
    let mut number = 1;
    loop {
        let suffix = match number {
            1 => format!(".yedek-{stamp}"),
            n => format!(".yedek-{stamp}-{n}"),
        };
        match create(&sibling(path, &suffix), text) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists && number < 100 => number += 1,
            result => return result,
        }
    }
}

/// Through a temporary file, so the old content stays until the new one is complete.
pub fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    replace_if(path, text, || true).map(|_| ())
}

/// Like `replace`, but asks `ready` right before. Returns false, with nothing changed, if it says no.
fn replace_if(path: &Path, text: &str, ready: impl FnOnce() -> bool) -> std::io::Result<bool> {
    let temporary = sibling(path, &format!(".gecici-{}", std::process::id()));
    // Writers take turns, so one that is already there was left behind.
    let _ = fs::remove_file(&temporary);
    create(&temporary, text)?;
    let renamed = if ready() { fs::rename(&temporary, path).map(|()| true) } else { Ok(false) };
    if !matches!(renamed, Ok(true)) {
        let _ = fs::remove_file(&temporary);
    }
    renamed
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPIKE: &str = include_str!("../../spikes/hook-settings.json");

    /// Settings with other keys and hooks, in an order that is not alphabetical.
    const USER: &str = r#"{
  "zeta": true,
  "hooks": {
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "echo bitti"
          }
        ]
      }
    ],
    "Notification": [
      {
        "matcher": "x",
        "hooks": [
          {
            "type": "http",
            "url": "http://127.0.0.1:9/baska"
          }
        ]
      }
    ]
  },
  "alfa": {
    "b": 1,
    "a": null
  }
}
"#;

    fn parse(text: &str) -> Value {
        serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap()
    }

    const EXE: &str = r"C:\Uygulama\masaustu-yaratigi.exe";
    const MOVED: &str = r"D:\Yeni yer\Masaustu-Yaratigi.exe";

    fn add_ours(json: &str) -> Result<String, String> {
        add_hooks(json, Path::new(EXE))
    }

    fn remove_ours(json: &str) -> Result<String, String> {
        remove_hooks(json, Path::new(EXE))
    }

    fn start_group(command: &str) -> Value {
        json!({ "matcher": "startup|resume", "hooks": [
            { "type": "command", "command": command, "args": ["--baslat"], "timeout": 5 }
        ] })
    }

    /// The hooks tried in the spike, plus the one that starts the app.
    fn working() -> Value {
        let mut settings = parse(SPIKE);
        settings["hooks"]["SessionStart"] = json!([start_group(EXE)]);
        // Added after the spike.
        for event in SUBAGENT {
            settings["hooks"][event] = json!([{ "hooks": [
                { "type": "http", "url": url(), "timeout": 2 }
            ] }]);
        }
        settings
    }

    const SUBAGENT: [&str; 2] = ["SubagentStart", "SubagentStop"];

    #[test]
    fn empty_file_gets_the_working_hook_set() {
        for empty in ["", "  \r\n", "{}", "\u{feff}", "\u{feff}{}"] {
            assert_eq!(parse(&add_ours(empty).unwrap()), working());
            assert_eq!(remove_ours(empty).unwrap(), empty);
        }
    }

    #[test]
    fn keeps_existing_hooks() {
        let (before, after) = (parse(USER), parse(&add_ours(USER).unwrap()));
        assert_eq!(after["zeta"], before["zeta"]);
        assert_eq!(after["alfa"], before["alfa"]);
        assert_eq!(after["hooks"]["Notification"], before["hooks"]["Notification"]);
        assert_eq!(after["hooks"]["Stop"][0], before["hooks"]["Stop"][0]);
        assert_eq!(after["hooks"]["Stop"][1], parse(SPIKE)["hooks"]["Stop"][0]);
    }

    #[test]
    fn adding_twice_changes_nothing() {
        let once = add_ours(USER).unwrap();
        assert_eq!(add_ours(&once).unwrap(), once);
        // Recognised by URL, whatever else the user changed.
        let edited = once.replace("\"timeout\": 2", "\"timeout\": 5");
        assert_eq!(add_ours(&edited).unwrap(), edited);
    }

    #[test]
    fn remove_restores_original() {
        assert_eq!(remove_ours(&add_ours(USER).unwrap()).unwrap(), USER);
        assert_eq!(remove_ours(&add_ours("{}").unwrap()).unwrap(), "{}");
        assert_eq!(remove_ours(USER).unwrap(), USER);
        let crlf = USER.replace('\n', "\r\n");
        assert_eq!(remove_ours(&add_ours(&crlf).unwrap()).unwrap(), crlf);
    }

    #[test]
    fn removing_keeps_a_hook_sharing_our_group() {
        let text = json!({ "hooks": { "Stop": [{ "hooks": [
            { "type": "http", "url": url() },
            { "type": "command", "command": "echo" },
        ] }] } });
        let after = parse(&remove_ours(&text.to_string()).unwrap());
        let kept = json!([{ "type": "command", "command": "echo" }]);
        assert_eq!(after["hooks"]["Stop"][0]["hooks"], kept);
    }

    #[test]
    fn new_path_replaces_the_old_one() {
        let old = add_ours(USER).unwrap();
        let new = add_hooks(&old, Path::new(MOVED)).unwrap();
        let mut expected = parse(&old);
        expected["hooks"]["SessionStart"] = json!([start_group(MOVED)]);
        assert_eq!(parse(&new), expected);
        assert_eq!(add_hooks(&new, Path::new(MOVED)).unwrap(), new);
        // Removing works from either place.
        assert_eq!(remove_ours(&new).unwrap(), USER);
        assert_eq!(remove_hooks(&old, Path::new(MOVED)).unwrap(), USER);
    }

    #[test]
    fn status_tells_installed_missing_and_partial() {
        let ours = |json: &str| status(json, Path::new(EXE));
        for none in ["", "{}", USER] {
            assert_eq!(ours(none), Ok(Hooks::Missing));
        }
        let all = add_ours(USER).unwrap();
        assert_eq!(ours(&all), Ok(Hooks::Installed));
        // The app was moved.
        assert_eq!(status(&all, Path::new(MOVED)), Ok(Hooks::Partial));
        // Any one of the hooks is gone, or only one is there.
        for event in EVENTS.iter().map(|(event, _)| *event).chain([START]) {
            let mut some = working();
            let one = some["hooks"].as_object_mut().unwrap().shift_remove(event).unwrap();
            assert_eq!(ours(&some.to_string()), Ok(Hooks::Partial), "{event}");
            let mut hooks = Map::new();
            hooks.insert(event.into(), one);
            assert_eq!(ours(&json!({ "hooks": hooks }).to_string()), Ok(Hooks::Partial), "{event}");
        }
        assert!(ours("{ bozuk").is_err());
    }

    #[test]
    fn an_install_without_the_subagent_hooks_is_completed() {
        let mut old = working();
        for event in SUBAGENT {
            old["hooks"].as_object_mut().unwrap().shift_remove(event).unwrap();
        }
        let text = old.to_string();
        assert_eq!(status(&text, Path::new(EXE)), Ok(Hooks::Partial));
        let new = add_ours(&text).unwrap();
        assert_eq!(parse(&new), working());
        assert_eq!(status(&new, Path::new(EXE)), Ok(Hooks::Installed));
        assert_eq!(remove_ours(&new).unwrap(), "{}");
    }

    #[test]
    fn foreign_session_start_hooks_are_kept() {
        let foreign = json!([
            { "matcher": "startup", "hooks": [{ "type": "command", "command": "echo" }] },
            { "hooks": [{ "type": "command", "command": r"C:\Baska\baska.exe", "args": ["--baslat"] }] },
            { "hooks": [{ "type": "command", "command": EXE, "args": ["--baska"] }] },
        ]);
        let settings = json!({ "hooks": { "SessionStart": foreign } });
        let before = serde_json::to_string_pretty(&settings).unwrap();
        let after = add_ours(&before).unwrap();
        let mut expected = foreign.clone();
        expected.as_array_mut().unwrap().push(start_group(EXE));
        assert_eq!(parse(&after)["hooks"]["SessionStart"], expected);
        assert_eq!(remove_ours(&after).unwrap(), before);
    }

    #[test]
    fn a_bom_is_kept() {
        let text = format!("\u{feff}{USER}");
        let added = add_ours(&text).unwrap();
        assert!(added.starts_with('\u{feff}') && !added[3..].contains('\u{feff}'));
        assert_eq!(remove_ours(&added).unwrap(), text);
    }

    #[test]
    fn invalid_json_is_error() {
        for bad in [
            "{",
            "// yorum\n{}",
            "{\"a\": 1,}",
            "[]",
            "{\"hooks\": []}",
            "{\"hooks\": null}",
            "{\"hooks\": {\"Stop\": {}}}",
            "{\"hooks\": {\"SessionStart\": {}}}",
        ] {
            assert!(add_ours(bad).is_err(), "{bad}");
            assert!(remove_ours(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn keeps_key_order() {
        let after = add_ours(&format!("\u{feff}{USER}")).unwrap();
        assert!(after.starts_with('\u{feff}'));
        let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        for text in [after.clone(), remove_ours(&after).unwrap()] {
            let value = parse(&text);
            assert_eq!(keys(&value), ["zeta", "hooks", "alfa"]);
            assert_eq!(keys(&value["alfa"]), ["b", "a"]);
            assert_eq!(keys(&value["hooks"])[..2], ["Stop", "Notification"]);
        }
    }

    /// A fresh temporary folder, removed when dropped.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("install-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn file_is_backed_up_and_replaced() {
        let folder = Folder::new("replace");
        let path = folder.0.join("settings.json");
        fs::write(&path, USER).unwrap();
        assert_eq!(update_file(&path, add_ours), Ok(true));
        assert_eq!(fs::read_to_string(&path).unwrap(), add_ours(USER).unwrap());
        let names = folder.names();
        assert_eq!((names.len(), names[0].as_str()), (2, "settings.json"));
        assert!(names[1].starts_with("settings.json.yedek-"));
        assert_eq!(fs::read_to_string(folder.0.join(&names[1])).unwrap(), USER);

        // Nothing to change: no new backup.
        assert_eq!(update_file(&path, add_ours), Ok(false));
        assert_eq!(folder.names(), names);
    }

    #[test]
    fn missing_file_is_created_only_when_adding() {
        let folder = Folder::new("missing");
        let path = folder.0.join(".claude").join("settings.json");
        assert_eq!(update_file(&path, remove_ours), Ok(false));
        assert!(folder.names().is_empty());
        assert_eq!(update_file(&path, add_ours), Ok(true));
        assert_eq!(parse(&fs::read_to_string(&path).unwrap()), working());
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn older_backups_are_never_overwritten() {
        let folder = Folder::new("backup");
        let path = folder.0.join("settings.json");
        backup(&path, "1", "t").unwrap();
        backup(&path, "2", "t").unwrap();
        assert_eq!(folder.names(), ["settings.json.yedek-t", "settings.json.yedek-t-2"]);
        assert_eq!(fs::read_to_string(folder.0.join("settings.json.yedek-t")).unwrap(), "1");
    }

    #[test]
    fn a_file_changed_meanwhile_is_left_alone() {
        for before in [Some(USER), None] {
            let folder = Folder::new("meanwhile");
            let path = folder.0.join("settings.json");
            if let Some(before) = before {
                fs::write(&path, before).unwrap();
            }
            let result = update_file(&path, |json| {
                fs::write(&path, "{}").unwrap();
                add_ours(json)
            });
            assert!(result.unwrap_err().contains("başka bir program"));
            assert_eq!(fs::read_to_string(&path).unwrap(), "{}");
            assert!(!folder.names().iter().any(|name| name.contains(".gecici-")));
        }
    }

    #[test]
    fn errors_leave_the_file_alone() {
        let folder = Folder::new("error");
        let path = folder.0.join("settings.json");
        fs::write(&path, "{ bozuk").unwrap();
        assert!(update_file(&path, add_ours).is_err());
        assert_eq!(folder.names(), ["settings.json"]);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ bozuk");

        // The temporary file cannot be written.
        fs::write(&path, USER).unwrap();
        fs::create_dir(sibling(&path, &format!(".gecici-{}", std::process::id()))).unwrap();
        assert!(update_file(&path, add_ours).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), USER);
    }
}
