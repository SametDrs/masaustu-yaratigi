//! Adds the app's hooks to Claude Code's `settings.json` and takes them out again. Everything else
//! in the file is kept, and the file is backed up before it changes.

use crate::server;
use serde_json::{json, Map, Value};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// The events the app listens to, each with its matcher.
const EVENTS: [(&str, Option<&str>); 9] = [
    ("UserPromptSubmit", None),
    ("PermissionRequest", None),
    ("PreToolUse", Some("AskUserQuestion")),
    ("PostToolUse", None),
    ("PostToolUseFailure", None),
    ("Stop", None),
    ("StopFailure", None),
    ("Interrupt", None),
    ("SessionEnd", None),
];

type Edit = fn(&mut Map<String, Value>) -> Result<(), String>;

/// Returns `json` unchanged if every hook is already there.
pub fn add_hooks(json: &str) -> Result<String, String> {
    rewrite(json, add)
}

/// Returns `json` unchanged if none of our hooks is there.
pub fn remove_hooks(json: &str) -> Result<String, String> {
    rewrite(json, remove)
}

fn url() -> String {
    format!("http://127.0.0.1:{}/claude", server::PORT)
}

fn is_ours(hook: &Value) -> bool {
    hook.get("url").and_then(Value::as_str) == Some(url().as_str())
}

fn rewrite(json: &str, edit: Edit) -> Result<String, String> {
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
    match EVENTS.iter().find(|(event, _)| hooks.get(*event).is_some_and(|v| !v.is_array())) {
        Some((event, _)) => Err(format!("\"hooks.{event}\" bir liste değil.")),
        None => Ok(()),
    }
}

fn add(root: &mut Map<String, Value>) -> Result<(), String> {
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
    Ok(())
}

/// Also drops whatever is left empty by taking our hooks out. `retain` keeps the key order.
fn remove(root: &mut Map<String, Value>) -> Result<(), String> {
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
            list.retain(|hook| !is_ours(hook));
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

/// Applies `change` to the file at `path`; a missing file counts as empty. Returns whether the file
/// was written. An existing file is first copied next to itself, and on any error it stays as it was.
pub fn update_file(
    path: &Path,
    change: fn(&str) -> Result<String, String>,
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
    let old = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(format!("Dosya okunamadı ({error}).")),
    };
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
    replace(&path, &new).map_err(|e| format!("Dosya yazılamadı ({e})."))?;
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

fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let temporary = sibling(path, &format!(".gecici-{}", std::process::id()));
    create(&temporary, text)?;
    let renamed = fs::rename(&temporary, path);
    if renamed.is_err() {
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
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn empty_file_gets_the_working_hook_set() {
        for empty in ["", "  \r\n", "{}", "\u{feff}", "\u{feff}{}"] {
            assert_eq!(parse(&add_hooks(empty).unwrap()), parse(SPIKE));
            assert_eq!(remove_hooks(empty).unwrap(), empty);
        }
    }

    #[test]
    fn keeps_existing_hooks() {
        let (before, after) = (parse(USER), parse(&add_hooks(USER).unwrap()));
        assert_eq!(after["zeta"], before["zeta"]);
        assert_eq!(after["alfa"], before["alfa"]);
        assert_eq!(after["hooks"]["Notification"], before["hooks"]["Notification"]);
        assert_eq!(after["hooks"]["Stop"][0], before["hooks"]["Stop"][0]);
        assert_eq!(after["hooks"]["Stop"][1], parse(SPIKE)["hooks"]["Stop"][0]);
    }

    #[test]
    fn adding_twice_changes_nothing() {
        let once = add_hooks(USER).unwrap();
        assert_eq!(add_hooks(&once).unwrap(), once);
        // Recognised by URL, whatever else the user changed.
        let edited = once.replace("\"timeout\": 2", "\"timeout\": 5");
        assert_eq!(add_hooks(&edited).unwrap(), edited);
    }

    #[test]
    fn remove_restores_original() {
        assert_eq!(remove_hooks(&add_hooks(USER).unwrap()).unwrap(), USER);
        assert_eq!(remove_hooks(&add_hooks("{}").unwrap()).unwrap(), "{}");
        assert_eq!(remove_hooks(USER).unwrap(), USER);
        let crlf = USER.replace('\n', "\r\n");
        assert_eq!(remove_hooks(&add_hooks(&crlf).unwrap()).unwrap(), crlf);
    }

    #[test]
    fn removing_keeps_a_hook_sharing_our_group() {
        let text = json!({ "hooks": { "Stop": [{ "hooks": [
            { "type": "http", "url": url() },
            { "type": "command", "command": "echo" },
        ] }] } });
        let after = parse(&remove_hooks(&text.to_string()).unwrap());
        let kept = json!([{ "type": "command", "command": "echo" }]);
        assert_eq!(after["hooks"]["Stop"][0]["hooks"], kept);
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
        ] {
            assert!(add_hooks(bad).is_err(), "{bad}");
            assert!(remove_hooks(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn keeps_key_order() {
        let after = add_hooks(&format!("\u{feff}{USER}")).unwrap();
        assert!(!after.starts_with('\u{feff}'));
        let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        for text in [after.clone(), remove_hooks(&after).unwrap()] {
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
        assert_eq!(update_file(&path, add_hooks), Ok(true));
        assert_eq!(fs::read_to_string(&path).unwrap(), add_hooks(USER).unwrap());
        let names = folder.names();
        assert_eq!((names.len(), names[0].as_str()), (2, "settings.json"));
        assert!(names[1].starts_with("settings.json.yedek-"));
        assert_eq!(fs::read_to_string(folder.0.join(&names[1])).unwrap(), USER);

        // Nothing to change: no new backup.
        assert_eq!(update_file(&path, add_hooks), Ok(false));
        assert_eq!(folder.names(), names);
    }

    #[test]
    fn missing_file_is_created_only_when_adding() {
        let folder = Folder::new("missing");
        let path = folder.0.join(".claude").join("settings.json");
        assert_eq!(update_file(&path, remove_hooks), Ok(false));
        assert!(folder.names().is_empty());
        assert_eq!(update_file(&path, add_hooks), Ok(true));
        assert_eq!(parse(&fs::read_to_string(&path).unwrap()), parse(SPIKE));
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
    fn errors_leave_the_file_alone() {
        let folder = Folder::new("error");
        let path = folder.0.join("settings.json");
        fs::write(&path, "{ bozuk").unwrap();
        assert!(update_file(&path, add_hooks).is_err());
        assert_eq!(folder.names(), ["settings.json"]);
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ bozuk");

        // The temporary file cannot be written.
        fs::write(&path, USER).unwrap();
        fs::create_dir(sibling(&path, &format!(".gecici-{}", std::process::id()))).unwrap();
        assert!(update_file(&path, add_hooks).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), USER);
    }
}
