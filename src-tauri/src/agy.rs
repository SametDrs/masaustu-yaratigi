//! Connects Antigravity (agy): adds our hooks to its `hooks.json`, and for approvals in the CLI our
//! command to its `statusLine`. Like in `install.rs`, everything else is kept and backed up first.

use crate::install::{read, rewrite, update_file};
use crate::relay::{HOOK_ARG, STATUS_ARG};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::GetShortPathNameW;

/// Our entry in `hooks.json`; each entry there has a name.
const NAME: &str = "masaustu-yaratigi";
const QUESTION: &str = "ask_question";
/// The events with a tool, each only for questions: agy waits for every hook.
const TOOL_EVENTS: [&str; 2] = ["PreToolUse", "PostToolUse"];
const EVENTS: [&str; 2] = ["PreInvocation", "Stop"];
/// In seconds. The relay never needs it.
const TIMEOUT: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Hooks,
    /// Approvals in the CLI, by way of its status line.
    Approvals,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Installed,
    Missing,
    /// Something is missing or changed, or names another path.
    Partial,
    /// The user has a status line of their own.
    Blocked,
    /// Antigravity, or its CLI, is not on this computer.
    Absent,
}

impl Part {
    /// `gemini`: the user's `.gemini`.
    fn file(self, gemini: &Path) -> PathBuf {
        match self {
            Part::Hooks => gemini.join("config").join("hooks.json"),
            Part::Approvals => gemini.join("antigravity-cli").join("settings.json"),
        }
    }

    /// Whether Antigravity, or its CLI, is there. `.gemini` alone does not tell: Gemini CLI makes
    /// that too.
    fn present(self, gemini: &Path) -> bool {
        gemini.join("antigravity-cli").is_dir()
            || (self == Part::Hooks && gemini.join("config").is_dir())
    }

    fn argument(self) -> &'static str {
        match self {
            Part::Hooks => HOOK_ARG,
            Part::Approvals => STATUS_ARG,
        }
    }

    fn add(self, json: &str, command: &str) -> Result<String, String> {
        rewrite(json, |root| match self {
            Part::Hooks => add_hooks(root, command),
            Part::Approvals => add_status_line(root, command),
        })
    }

    fn remove(self, json: &str) -> Result<String, String> {
        rewrite(json, |root| {
            match self {
                Part::Hooks => remove_hooks(root),
                Part::Approvals => root.retain(|key, line| key != STATUS_LINE || !is_ours(line, STATUS_ARG)),
            }
            Ok(())
        })
    }

    fn status(self, json: &str, command: Result<String, String>) -> Result<Status, String> {
        Ok(if self.remove(json)? == json {
            // Adding a status line only fails where another one is.
            if self == Part::Approvals && self.add(json, "").is_err() {
                Status::Blocked
            } else {
                Status::Missing
            }
        } else if command.is_ok_and(|command| self.add(json, &command).as_deref() == Ok(json)) {
            Status::Installed
        } else {
            Status::Partial
        })
    }
}

/// Whether the file name is that of this app: the long one, or one Windows gives it in 8.3 form
/// (`MASAUS~1.EXE`, or `MA1F3A~1.EXE` when many names start alike).
fn is_app(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let Some(stem) = name.strip_suffix(".exe") else { return false };
    if stem == env!("CARGO_PKG_NAME") {
        return true;
    }
    let Some((head, number)) = stem.split_once('~') else { return false };
    let hashed = head.len() == 6
        && head.strip_prefix("ma").is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()));
    stem.len() <= 8
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
        && (hashed || (head.len() >= 5 && "masaus".starts_with(head)))
}

/// Whether the hook or status line runs this app, wherever it was and whatever its path looked like
/// when that was added.
fn is_ours(hook: &Value, argument: &str) -> bool {
    if hook.get("type").and_then(Value::as_str) != Some("command") {
        return false;
    }
    let command = hook.get("command").and_then(Value::as_str);
    command.and_then(|command| command.rsplit_once(' ')).is_some_and(|(path, last)| {
        let name = Path::new(path).file_name().and_then(|name| name.to_str());
        last == argument && name.is_some_and(is_app)
    })
}

/// Our hooks in our entry: the event, the matcher of the group a hook is in, and the hook.
fn ours(entry: &Map<String, Value>) -> Vec<(&str, Option<&Value>, &Value)> {
    let mut found = Vec::new();
    for (event, list) in entry {
        for item in list.as_array().into_iter().flatten() {
            if is_ours(item, HOOK_ARG) {
                found.push((event.as_str(), None, item));
            }
            let hooks = item.get("hooks").and_then(Value::as_array);
            for hook in hooks.into_iter().flatten().filter(|hook| is_ours(hook, HOOK_ARG)) {
                found.push((event.as_str(), item.get("matcher"), hook));
            }
        }
    }
    found
}

/// Whether every hook of ours is there once, as it should be, and nothing else of ours. Where in
/// the lists they are does not matter.
fn complete(entry: &Map<String, Value>, hook: &Value) -> bool {
    let found = ours(entry);
    let question = Value::from(QUESTION);
    entry.get("enabled").is_none_or(|enabled| *enabled != false)
        && found.len() == TOOL_EVENTS.len() + EVENTS.len()
        && TOOL_EVENTS.iter().all(|event| found.contains(&(*event, Some(&question), hook)))
        && EVENTS.iter().all(|event| found.contains(&(*event, None, hook)))
}

fn add_hooks(root: &mut Map<String, Value>, command: &str) -> Result<(), String> {
    let entry = root.entry(NAME).or_insert_with(|| json!({}));
    let entry = entry.as_object_mut().ok_or(format!("\"{NAME}\" bir nesne değil."))?;
    let hook = json!({ "type": "command", "command": command, "timeout": TIMEOUT });
    // Moving them to the end of the lists would change the file for nothing.
    if complete(entry, &hook) {
        return Ok(());
    }
    strip(entry);
    // Installing also turns on what was turned off.
    entry.retain(|key, value| key != "enabled" || *value != false);
    let mut put = |event: &str, value: Value| {
        let list = entry.entry(event).or_insert_with(|| json!([])).as_array_mut();
        list.map(|list| list.push(value)).ok_or(format!("\"{NAME}.{event}\" bir liste değil."))
    };
    for event in TOOL_EVENTS {
        put(event, json!({ "matcher": QUESTION, "hooks": [hook] }))?;
    }
    for event in EVENTS {
        put(event, hook.clone())?;
    }
    Ok(())
}

/// Takes our hooks out of our entry, with whatever that leaves empty. Returns whether there were any.
fn strip(entry: &mut Map<String, Value>) -> bool {
    let mut removed_any = false;
    entry.retain(|_, list| {
        let Some(list) = list.as_array_mut() else { return true };
        let mut removed = false;
        list.retain_mut(|item| {
            if is_ours(item, HOOK_ARG) {
                removed = true;
                return false;
            }
            // Hooks for a tool are one level deeper.
            let Some(hooks) = item.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let count = hooks.len();
            hooks.retain(|hook| !is_ours(hook, HOOK_ARG));
            let cut = hooks.len() < count;
            removed |= cut;
            !(cut && hooks.is_empty())
        });
        removed_any |= removed;
        !(removed && list.is_empty())
    });
    removed_any
}

fn remove_hooks(root: &mut Map<String, Value>) {
    let Some(entry) = root.get_mut(NAME).and_then(Value::as_object_mut) else { return };
    // Without a list of hooks the rest, such as `enabled`, means nothing.
    if strip(entry) && !entry.values().any(Value::is_array) {
        root.retain(|key, _| key != NAME);
    }
}

const STATUS_LINE: &str = "statusLine";

fn add_status_line(root: &mut Map<String, Value>, command: &str) -> Result<(), String> {
    if root.get(STATUS_LINE).is_some_and(|line| !line.is_null() && !is_ours(line, STATUS_ARG)) {
        return Err("Başka bir durum satırı kurulu, ona dokunulmaz.".into());
    }
    // We print nothing, so agy's own line stays as it was.
    let line = json!({
        "type": "command", "command": command, "padding": 0, "enabled": true,
        "stack_with_default": true,
    });
    root.insert(STATUS_LINE.into(), line);
    Ok(())
}

/// Whether `cmd /c` takes the path as it is, without quotes. Quotes would have to survive agy's own
/// handling and that of `cmd`, which differ from version to version.
fn plain(path: &str) -> bool {
    !path.contains(|c: char| c.is_whitespace() || c.is_control() || "&|<>^()%!\"',;=`*?".contains(c))
}

/// The command agy is to run. `shorten` finds the 8.3 name of a path.
fn command(
    exe: &Path,
    argument: &str,
    shorten: impl Fn(&Path) -> Option<PathBuf>,
) -> Result<String, String> {
    let usable = |path: &Path| path.to_str().filter(|path| plain(path)).map(str::to_owned);
    let path = usable(exe).or_else(|| usable(&shorten(exe)?));
    path.map(|path| format!("{path} {argument}")).ok_or_else(|| {
        "Uygulamanın klasör yolunda boşluk ya da özel karakter var, Antigravity onu çalıştıramaz. \
         Uygulamayı boşluksuz bir klasöre kurup yeniden dene."
            .into()
    })
}

/// The path with 8.3 names, where the drive has them.
fn short_path(path: &Path) -> Option<PathBuf> {
    let long: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut short = vec![0u16; 32 * 1024];
    // SAFETY: the path is terminated, and the buffer knows its length.
    let length = unsafe { GetShortPathNameW(PCWSTR(long.as_ptr()), Some(&mut short)) } as usize;
    // Zero is an error, and more than fits is the length it would take.
    (1..short.len()).contains(&length).then(|| OsString::from_wide(&short[..length]).into())
}

fn own_command(part: Part) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Uygulamanın yolu bulunamadı ({e})."))?;
    command(&exe, part.argument(), short_path)
}

fn gemini() -> Result<PathBuf, String> {
    let home = std::env::var_os("USERPROFILE").ok_or("Kullanıcı klasörü bulunamadı.")?;
    Ok(Path::new(&home).join(".gemini"))
}

fn status_in(gemini: &Path, part: Part, command: Result<String, String>) -> Result<Status, String> {
    if !part.present(gemini) {
        return Ok(Status::Absent);
    }
    part.status(read(&part.file(gemini))?.as_deref().unwrap_or(""), command)
}

fn add_in(gemini: &Path, part: Part, command: &str) -> Result<(), String> {
    if !part.present(gemini) {
        return Err("Antigravity bulunamadı.".into());
    }
    // The page may show the link as it was; the status line is of no use without the hooks.
    if part == Part::Approvals {
        let hooks = command.strip_suffix(STATUS_ARG).map(|path| format!("{path}{HOOK_ARG}"));
        let hooks = hooks.ok_or_else(|| String::from("Komut okunamadı."));
        if status_in(gemini, Part::Hooks, hooks)? != Status::Installed {
            return Err("Önce Antigravity bağlantısını kur.".into());
        }
    }
    update_file(&part.file(gemini), |json| part.add(json, command)).map(|_| ())
}

fn remove_in(gemini: &Path, part: Part) -> Result<(), String> {
    update_file(&part.file(gemini), |json| part.remove(json)).map(|_| ())
}

/// Says which file an error is about.
fn named(part: Part, result: Result<(), String>) -> Result<(), String> {
    let file = match part {
        Part::Hooks => "Antigravity hooks.json",
        Part::Approvals => "Antigravity settings.json",
    };
    result.map_err(|e| format!("{file} değiştirilmedi. {e}"))
}

/// Each part on its own: an error in one does not keep the other.
fn remove_all_in(gemini: &Path) -> Result<(), String> {
    let results = [Part::Approvals, Part::Hooks].map(|part| named(part, remove_in(gemini, part)));
    let errors: Vec<_> = results.into_iter().filter_map(Result::err).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join(" ")) }
}

pub fn status(part: Part) -> Result<Status, String> {
    status_in(&gemini()?, part, own_command(part))
}

pub fn add(part: Part) -> Result<(), String> {
    named(part, gemini().and_then(|gemini| add_in(&gemini, part, &own_command(part)?)))
}

/// Approvals alone, or with the hooks everything: without them the status line is of no use.
pub fn remove(part: Part) -> Result<(), String> {
    let gemini = gemini()?;
    match part {
        Part::Hooks => remove_all_in(&gemini),
        Part::Approvals => named(part, remove_in(&gemini, part)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const COMMAND: &str = r"C:\Uygulama\masaustu-yaratigi.exe --agy-olay";
    const MOVED: &str = r"D:\Yeni\MASAUS~1.EXE --agy-olay";
    const LINE: &str = r"C:\Uygulama\masaustu-yaratigi.exe --agy-durum";

    /// Another program's hooks, in an order that is not alphabetical.
    const USER: &str = r#"{
  "zeta": {
    "Stop": [
      {
        "type": "command",
        "command": "echo bitti"
      }
    ]
  },
  "alfa": {
    "PreToolUse": [
      {
        "matcher": ".*",
        "hooks": [
          {
            "type": "command",
            "command": "echo arac"
          }
        ]
      }
    ],
    "enabled": false
  }
}
"#;
    /// Settings without a status line, and with one of the user's own.
    const PLAIN: &str = "{\n  \"notifications\": true\n}\n";
    const OTHER_LINE: &str = "{\n  \"statusLine\": {\n    \"type\": \"command\",\n    \"command\": \"echo satir\"\n  }\n}\n";

    fn parse(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    /// The shape that worked in the spike.
    fn entry(command: &str) -> Value {
        let hook = json!({ "type": "command", "command": command, "timeout": 5 });
        json!({
            "PreToolUse": [{ "matcher": "ask_question", "hooks": [hook] }],
            "PostToolUse": [{ "matcher": "ask_question", "hooks": [hook] }],
            "PreInvocation": [hook],
            "Stop": [hook],
        })
    }

    fn hooks_status(json: &str, command: &str) -> Status {
        Part::Hooks.status(json, Ok(command.into())).unwrap()
    }

    #[test]
    fn hooks_are_added_next_to_the_others_and_removed_again() {
        let added = Part::Hooks.add(USER, COMMAND).unwrap();
        let mut expected = parse(USER);
        expected[NAME] = entry(COMMAND);
        assert_eq!(parse(&added), expected);
        assert_eq!(Part::Hooks.add(&added, COMMAND).unwrap(), added);
        assert_eq!(Part::Hooks.remove(&added).unwrap(), USER);
        assert_eq!(Part::Hooks.remove(USER).unwrap(), USER);
        for empty in ["", "{}"] {
            let added = Part::Hooks.add(empty, COMMAND).unwrap();
            assert_eq!(parse(&added), json!({ NAME: entry(COMMAND) }));
            assert_eq!(parse(&Part::Hooks.remove(&added).unwrap()), json!({}));
        }
    }

    #[test]
    fn no_hook_is_added_for_every_tool() {
        let added = parse(&Part::Hooks.add("", COMMAND).unwrap());
        for event in TOOL_EVENTS {
            assert_eq!(added[NAME][event][0]["matcher"], "ask_question");
        }
    }

    #[test]
    fn hooks_of_a_moved_app_are_replaced() {
        let old = Part::Hooks.add(USER, MOVED).unwrap();
        assert_eq!(hooks_status(&old, COMMAND), Status::Partial);
        let new = Part::Hooks.add(&old, COMMAND).unwrap();
        assert_eq!(parse(&new)[NAME], entry(COMMAND));
        assert_eq!(hooks_status(&new, COMMAND), Status::Installed);
        assert_eq!(Part::Hooks.remove(&old).unwrap(), USER);
    }

    #[test]
    fn hook_status_tells_every_state() {
        for none in ["", "{}", USER] {
            assert_eq!(hooks_status(none, COMMAND), Status::Missing);
        }
        let mut some = json!({ NAME: entry(COMMAND) });
        assert_eq!(hooks_status(&some.to_string(), COMMAND), Status::Installed);
        // Turned off by the user: installing turns it on.
        some[NAME]["enabled"] = false.into();
        assert_eq!(hooks_status(&some.to_string(), COMMAND), Status::Partial);
        assert_eq!(parse(&Part::Hooks.add(&some.to_string(), COMMAND).unwrap())[NAME], entry(COMMAND));
        assert_eq!(Part::Hooks.remove(&some.to_string()).unwrap(), "{}");
        for event in TOOL_EVENTS.into_iter().chain(EVENTS) {
            let mut some = json!({ NAME: entry(COMMAND) });
            some[NAME].as_object_mut().unwrap().shift_remove(event).unwrap();
            assert_eq!(hooks_status(&some.to_string(), COMMAND), Status::Partial, "{event}");
        }
        // The app is where agy cannot start it.
        let all = json!({ NAME: entry(COMMAND) }).to_string();
        assert_eq!(Part::Hooks.status(&all, Err("yol".into())), Ok(Status::Partial));
        assert_eq!(Part::Hooks.status("{}", Err("yol".into())), Ok(Status::Missing));
    }

    #[test]
    fn a_foreign_hook_under_our_name_is_kept() {
        let foreign = json!({ "type": "command", "command": "echo" });
        let old = json!({ "type": "command", "command": MOVED });
        let shared = json!({ "matcher": "x", "hooks": [foreign, old] });
        let text = json!({ NAME: { "Stop": [foreign], "PreToolUse": [shared] } }).to_string();
        let kept = json!({ "Stop": [foreign], "PreToolUse": [{ "matcher": "x", "hooks": [foreign] }] });
        assert_eq!(parse(&Part::Hooks.remove(&text).unwrap())[NAME], kept);
        let added = Part::Hooks.add(&text, COMMAND).unwrap();
        assert_eq!(hooks_status(&added, COMMAND), Status::Installed);
        assert_eq!(parse(&Part::Hooks.remove(&added).unwrap())[NAME], kept);
    }

    #[test]
    fn only_our_program_is_recognised() {
        let entry = |kind: &str, command: &str| json!({ "type": kind, "command": command });
        for ours in [
            r"C:\Uygulama\masaustu-yaratigi.exe",
            r"C:\UYGULA~1\MASAUS~1.EXE",
            r"C:\a\MASAU~12.EXE",
            r"C:\a\MA1F3A~1.EXE",
            "D:/a/Masaustu-Yaratigi.exe",
        ] {
            assert!(is_ours(&entry("command", &format!("{ours} {HOOK_ARG}")), HOOK_ARG), "{ours}");
        }
        for path in [
            r"C:\other\tool.exe",
            r"C:\a\masaustu-yaratigi-2.exe",
            r"C:\a\masaustu-yaratigi.cmd",
            r"C:\a\MASAUS~X.EXE",
            r"C:\a\MASTER~1.EXE",
            r"C:\a\MAXYZW~1.EXE",
            r"C:\masaustu-yaratigi.exe --baska",
        ] {
            let command = format!("{path} {STATUS_ARG}");
            assert!(!is_ours(&entry("command", &command), STATUS_ARG), "{path}");
        }
        assert!(!is_ours(&entry("http", LINE), STATUS_ARG));
        assert!(!is_ours(&json!({ "command": LINE }), STATUS_ARG));

        // A foreign program with our argument is left alone everywhere.
        let tool = |argument| entry("command", &format!(r"C:\other\tool.exe {argument}"));
        let line = json!({ "statusLine": tool(STATUS_ARG) }).to_string();
        assert_eq!(Part::Approvals.status(&line, Ok(LINE.into())), Ok(Status::Blocked));
        assert!(Part::Approvals.add(&line, LINE).is_err());
        assert_eq!(Part::Approvals.remove(&line).unwrap(), line);
        let hooks = json!({ NAME: { "Stop": [tool(HOOK_ARG)] } }).to_string();
        assert_eq!(hooks_status(&hooks, COMMAND), Status::Missing);
        assert_eq!(Part::Hooks.remove(&hooks).unwrap(), hooks);
        let added = parse(&Part::Hooks.add(&hooks, COMMAND).unwrap());
        assert_eq!(added[NAME]["Stop"][0], tool(HOOK_ARG));
    }

    #[test]
    fn complete_hooks_are_left_where_they_are() {
        let foreign = json!({ "type": "command", "command": "echo" });
        let mut some = json!({ NAME: entry(COMMAND) });
        some[NAME]["Stop"].as_array_mut().unwrap().push(foreign.clone());
        some[NAME]["PreToolUse"].as_array_mut().unwrap().push(json!({ "matcher": "x", "hooks": [foreign] }));
        let text = some.to_string();
        assert_eq!(hooks_status(&text, COMMAND), Status::Installed);
        assert_eq!(Part::Hooks.add(&text, COMMAND).unwrap(), text);

        // One of ours twice, or under an event it does not belong to, is not complete.
        let hook = some[NAME]["Stop"][0].clone();
        for event in ["Stop", "SessionEnd"] {
            let mut extra = some.clone();
            let entry = extra[NAME].as_object_mut().unwrap();
            entry.entry(event).or_insert_with(|| json!([])).as_array_mut().unwrap().push(hook.clone());
            assert_eq!(hooks_status(&extra.to_string(), COMMAND), Status::Partial, "{event}");
        }
    }

    #[test]
    fn a_bom_is_kept() {
        for (part, text, command) in [(Part::Hooks, USER, COMMAND), (Part::Approvals, PLAIN, LINE)] {
            let text = format!("\u{feff}{text}");
            let added = part.add(&text, command).unwrap();
            assert!(added.starts_with('\u{feff}'));
            assert_eq!(part.remove(&added).unwrap(), text);
        }
    }

    #[test]
    fn approvals_need_the_hooks() {
        let gemini = Gemini::new("early");
        let refused = Err("Önce Antigravity bağlantısını kur.".to_string());
        assert_eq!(add_in(&gemini.0, Part::Approvals, LINE), refused);
        // Hooks of an app that has moved since are not enough either.
        add_in(&gemini.0, Part::Hooks, MOVED).unwrap();
        assert_eq!(add_in(&gemini.0, Part::Approvals, LINE), refused);
        assert!(!gemini.file(Part::Approvals).exists());
        add_in(&gemini.0, Part::Hooks, COMMAND).unwrap();
        add_in(&gemini.0, Part::Approvals, LINE).unwrap();
        // They can be taken out whatever became of the hooks.
        gemini.write(Part::Hooks, "{}");
        remove_in(&gemini.0, Part::Approvals).unwrap();
        assert_eq!(gemini.status(Part::Approvals, LINE), Status::Missing);
    }

    #[test]
    fn unexpected_files_are_errors() {
        for part in [Part::Hooks, Part::Approvals] {
            for bad in ["{", "[]", "// yorum\n{}", "{\"a\": 1,}"] {
                assert!(part.add(bad, COMMAND).is_err(), "{bad}");
                assert!(part.remove(bad).is_err(), "{bad}");
                assert!(part.status(bad, Ok(COMMAND.into())).is_err(), "{bad}");
            }
        }
        for bad in [json!({ NAME: [] }), json!({ NAME: { "Stop": {} } })] {
            assert!(Part::Hooks.add(&bad.to_string(), COMMAND).is_err(), "{bad}");
            assert_eq!(Part::Hooks.remove(&bad.to_string()).unwrap(), bad.to_string());
        }
    }

    #[test]
    fn status_line_is_added_only_where_none_is() {
        let status = |json: &str| Part::Approvals.status(json, Ok(LINE.into())).unwrap();
        assert_eq!(status(PLAIN), Status::Missing);
        let added = Part::Approvals.add(PLAIN, LINE).unwrap();
        assert_eq!(parse(&added), json!({ "notifications": true, "statusLine": {
            "type": "command", "command": LINE, "padding": 0, "enabled": true,
            "stack_with_default": true,
        } }));
        assert_eq!(status(&added), Status::Installed);
        assert_eq!(Part::Approvals.add(&added, LINE).unwrap(), added);
        assert_eq!(Part::Approvals.remove(&added).unwrap(), PLAIN);

        // Moved, or turned off by agy.
        for old in [added.replace("Uygulama", "Eski"), added.replace("\"enabled\": true", "\"enabled\": false")] {
            assert_ne!(old, added);
            assert_eq!(status(&old), Status::Partial);
            assert_eq!(Part::Approvals.add(&old, LINE).unwrap(), added);
            assert_eq!(Part::Approvals.remove(&old).unwrap(), PLAIN);
        }

        for foreign in [OTHER_LINE, r#"{"statusLine": {"enabled": false}}"#, r#"{"statusLine": true}"#] {
            assert_eq!(status(foreign), Status::Blocked);
            assert!(Part::Approvals.add(foreign, LINE).is_err());
            assert_eq!(Part::Approvals.remove(foreign).unwrap(), foreign);
        }
        assert_eq!(status(r#"{"statusLine": null}"#), Status::Missing);
    }

    #[test]
    fn only_plain_paths_go_without_a_short_name() {
        let long = |_: &Path| -> Option<PathBuf> { panic!("not needed") };
        for exe in [r"C:\Uygulama\masaustu-yaratigi.exe", r"C:\Kullanıcılar\ş_1\a-b[2]+{c}.exe"] {
            assert_eq!(command(Path::new(exe), HOOK_ARG, long), Ok(format!("{exe} --agy-olay")));
        }
        for exe in [
            r"C:\Ad Soyad\y.exe", r"C:\a&b\y.exe", r"C:\a^b\y.exe", r"C:\%a%\y.exe", r"C:\a!b\y.exe",
            r"C:\a(1)\y.exe", r"C:\a,b\y.exe", r"C:\a;b\y.exe", r"C:\a=b\y.exe", r"C:\a'b\y.exe",
        ] {
            let exe = Path::new(exe);
            let short = |_: &Path| Some(PathBuf::from(r"C:\ADSOYA~1\y.exe"));
            assert_eq!(command(exe, STATUS_ARG, short), Ok(r"C:\ADSOYA~1\y.exe --agy-durum".into()));
            // The drive has no short names: the path comes back as it was.
            let error = command(exe, HOOK_ARG, |path| Some(path.into())).unwrap_err();
            assert!(error.contains("boşluk"), "{error}");
            assert!(command(exe, HOOK_ARG, |_| None).is_err());
        }
    }

    #[test]
    fn a_path_survives_json() {
        let command = r"C:\yeni\tr\masaustu-yaratigi.exe --agy-olay";
        let added = Part::Hooks.add("", command).unwrap();
        assert_eq!(parse(&added)[NAME]["Stop"][0]["command"], command);
    }

    /// A fresh `.gemini` in the temporary folder, removed when dropped.
    struct Gemini(PathBuf);

    impl Gemini {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("agy-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(path.join("antigravity-cli")).unwrap();
            Self(path)
        }

        fn file(&self, part: Part) -> PathBuf {
            part.file(&self.0)
        }

        fn write(&self, part: Part, text: &str) {
            fs::create_dir_all(self.file(part).parent().unwrap()).unwrap();
            fs::write(self.file(part), text).unwrap();
        }

        fn text(&self, part: Part) -> String {
            fs::read_to_string(self.file(part)).unwrap()
        }

        fn status(&self, part: Part, command: &str) -> Status {
            status_in(&self.0, part, Ok(command.into())).unwrap()
        }
    }

    impl Drop for Gemini {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn short_path_names_the_same_file() {
        let folder = Gemini::new("kisa ad");
        let file = folder.0.join("uzun adli dosya.txt");
        fs::write(&file, "x").unwrap();
        // Unchanged on a drive without short names.
        assert_eq!(fs::read_to_string(short_path(&file).unwrap()).unwrap(), "x");
        assert_eq!(short_path(&folder.0.join("yok.txt")), None);
        // What Windows really calls the app is recognised.
        let app = folder.0.join("masaustu-yaratigi.exe");
        fs::write(&app, "x").unwrap();
        let short = short_path(&app).unwrap();
        assert!(is_app(short.file_name().unwrap().to_str().unwrap()), "{short:?}");
    }

    #[test]
    fn files_are_backed_up_changed_and_restored() {
        let gemini = Gemini::new("files");
        gemini.write(Part::Hooks, USER);
        gemini.write(Part::Approvals, PLAIN);
        for (part, command) in [(Part::Hooks, COMMAND), (Part::Approvals, LINE)] {
            assert_eq!(gemini.status(part, command), Status::Missing);
            add_in(&gemini.0, part, command).unwrap();
            assert_eq!(gemini.status(part, command), Status::Installed);
            let folder = gemini.file(part).parent().unwrap().to_owned();
            assert_eq!(fs::read_dir(folder).unwrap().count(), 2, "no backup");
        }
        remove_all_in(&gemini.0).unwrap();
        assert_eq!((gemini.text(Part::Hooks), gemini.text(Part::Approvals)), (USER.into(), PLAIN.into()));
    }

    #[test]
    fn nothing_is_created_without_antigravity() {
        let gemini = Gemini::new("absent");
        fs::remove_dir_all(&gemini.0).unwrap();
        for part in [Part::Hooks, Part::Approvals] {
            assert_eq!(gemini.status(part, COMMAND), Status::Absent);
            assert_eq!(add_in(&gemini.0, part, COMMAND), Err("Antigravity bulunamadı.".into()));
        }
        assert_eq!(remove_all_in(&gemini.0), Ok(()));
        assert!(!gemini.0.exists());
        // Only Gemini CLI, which makes `.gemini` too.
        fs::create_dir(&gemini.0).unwrap();
        assert_eq!(gemini.status(Part::Hooks, COMMAND), Status::Absent);
        assert!(add_in(&gemini.0, Part::Hooks, COMMAND).is_err());
        assert_eq!(fs::read_dir(&gemini.0).unwrap().count(), 0);
        // The app without the CLI.
        fs::create_dir(gemini.0.join("config")).unwrap();
        assert_eq!(gemini.status(Part::Approvals, LINE), Status::Absent);
        assert!(add_in(&gemini.0, Part::Approvals, LINE).is_err());
        add_in(&gemini.0, Part::Hooks, COMMAND).unwrap();
        assert_eq!(gemini.status(Part::Hooks, COMMAND), Status::Installed);
        assert!(!gemini.0.join("antigravity-cli").exists());
    }

    #[test]
    fn one_broken_file_does_not_keep_the_other() {
        for (broken, whole, command) in
            [(Part::Hooks, Part::Approvals, LINE), (Part::Approvals, Part::Hooks, COMMAND)]
        {
            let gemini = Gemini::new("broken");
            // Approvals go in only after the hooks.
            add_in(&gemini.0, Part::Hooks, COMMAND).unwrap();
            add_in(&gemini.0, whole, command).unwrap();
            gemini.write(broken, "{ bozuk");
            assert!(remove_all_in(&gemini.0).unwrap_err().contains("değiştirilmedi"));
            assert_eq!(gemini.text(broken), "{ bozuk");
            assert_eq!(gemini.status(whole, command), Status::Missing);
        }
    }
}
