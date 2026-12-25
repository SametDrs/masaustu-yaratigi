//! What the agents run: `--claude-olay` for the hooks of Claude Code, `--agy-olay` for those of agy
//! and `--agy-durum` for its status line. It passes on the few fields the app needs and gets out of
//! the way: the agent waits for it, reads what it prints and may take that for a decision. So it
//! prints nothing, ends with 0 whatever happens, and never takes longer than a second. Claude Code
//! could call the app itself, but would then report an error at every hook while the app is closed.

use crate::window::{self, Life};
use crate::server::PID_HEADER;
use crate::{app, launch};
use serde_json::{json, Deserializer, Value};
use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::process::exit;
use std::time::Duration;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Performance::QueryPerformanceCounter;

pub const CLAUDE_ARG: &str = "--claude-olay";
pub const HOOK_ARG: &str = "--agy-olay";
pub const STATUS_ARG: &str = "--agy-durum";

/// After this the process ends, whatever it waits for. Starting it takes a little time too.
const TIME: Duration = Duration::from_millis(900);
/// The app runs on this computer, so it answers at once or not at all.
const CONNECT: Duration = Duration::from_millis(300);
/// What agy may run its commands with.
const SHELLS: [&str; 4] = ["cmd.exe", "powershell.exe", "pwsh.exe", "conhost.exe"];
/// The input repeats the user's prompt, so it can be large.
const INPUT_LIMIT: u64 = 16 * 1024 * 1024;
/// That of Claude Code can hold a whole edited file, before and after.
const CLAUDE_LIMIT: u64 = 64 * 1024 * 1024;
/// The fields of a Claude Code hook that the app reads.
const CLAUDE_FIELDS: [&str; 7] = [
    "hook_event_name", "session_id", "cwd", "tool_name", "tool_input", "agent_id", "background_tasks",
];
/// Programs a session is started from by hand. The desktop app is not among them.
const TERMINALS: [&str; 7] = [
    "cmd.exe", "powershell.exe", "pwsh.exe", "bash.exe", "nu.exe", "WindowsTerminal.exe", "Code.exe",
];

/// `status`: called for the status line, not for a hook.
pub fn run(status: bool) -> ! {
    // A panic would print and end with another code.
    std::panic::set_hook(Box::new(|_| exit(0)));
    // Claude Code started this agy, and tells about its end itself.
    let claude = std::env::var_os("CLAUDECODE").is_some_and(|value| !value.is_empty());
    if !claude && listening() {
        // agy may never close our input.
        std::thread::spawn(|| {
            std::thread::sleep(TIME);
            exit(0);
        });
        let _ = relay(status);
    }
    exit(0)
}

/// Called for a hook of Claude Code.
pub fn run_claude() -> ! {
    std::panic::set_hook(Box::new(|_| exit(0)));
    std::thread::spawn(|| {
        std::thread::sleep(TIME);
        exit(0);
    });
    // Read even if nobody wants it: Claude Code may be told that the pipe broke otherwise.
    let input = first_value(io::stdin().lock().take(CLAUDE_LIMIT));
    if listening() {
        let _ = input.and_then(|input| {
            let pid = agent()?;
            post(app::port(), "claude", Some(pid), &claude_report(&input).to_string()).ok()
        });
    }
    exit(0)
}

/// The process of the session whose start hook this is.
pub fn session() -> Option<u32> {
    agent()
}

/// Tells the running app about a session that began. Fails if the app does not answer.
pub fn opened(pid: u32) -> io::Result<()> {
    let report = json!({ "hook_event_name": "SessionStart", "session_id": "" });
    post(app::port(), "claude", Some(pid), &report.to_string())
}

/// Without the app, connecting to its port would take Windows seconds to give up.
fn listening() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("YARATIK_PORT").is_some() {
        return true;
    }
    launch::running()
}

fn relay(status: bool) -> Option<()> {
    let at = clock()?;
    let input = first_value(io::stdin().lock().take(INPUT_LIMIT))?;
    let mut report = if status { status_report(&input, at) } else { hook_report(&input) };
    // Without the process nobody could tell when the session is gone, or where its window is.
    report["pid"] = agent()?.into();
    post(app::port(), "agy", None, &report.to_string()).ok()
}

/// The same clock for all processes. It never goes back and is fine enough to tell any two apart.
fn clock() -> Option<u64> {
    let mut count = 0;
    // SAFETY: `count` is valid.
    unsafe { QueryPerformanceCounter(&mut count) }.ok()?;
    count.try_into().ok()
}

/// Does not wait for the end of the input.
fn first_value(input: impl Read) -> Option<Value> {
    Deserializer::from_reader(input).into_iter().next()?.ok()
}

/// The part of a Claude Code hook's input that the app may know.
fn claude_report(input: &Value) -> Value {
    let fields = CLAUDE_FIELDS.iter().filter_map(|key| Some(((*key).to_owned(), input.get(*key)?.clone())));
    Value::Object(fields.collect())
}

/// The part of a hook's input that the app may know. Of an error only that there is one.
fn hook_report(input: &Value) -> Value {
    let folders = [input.get("cwd"), input.get("workspacePaths").and_then(|list| list.get(0))];
    let mut folders = folders.into_iter().flatten().filter_map(Value::as_str);
    json!({
        "hookEventName": input.get("hookEventName"),
        "conversationId": input.get("conversationId"),
        "rootConversationId": input.get("rootConversationId"),
        "cwd": folders.find(|folder| !folder.trim().is_empty()),
        "toolCall": { "name": input.get("toolCall").and_then(|call| call.get("name")?.as_str()) },
        "terminationReason": input.get("terminationReason").and_then(Value::as_str),
        "error": input.get("error").is_some_and(filled),
        "fullyIdle": input.get("fullyIdle").and_then(Value::as_bool),
        "invocationNum": input.get("invocationNum").and_then(Value::as_u64),
    })
}

/// The same for the status line. `at` puts reports that overtook each other in order again.
fn status_report(input: &Value, at: u64) -> Value {
    json!({
        "hookEventName": "StatusLine",
        "conversationId": input.get("conversation_id"),
        "cwd": input.get("cwd").and_then(Value::as_str),
        "pending": input.get("tool_confirmation_pending") == Some(&Value::Bool(true)),
        "idle": input.get("agent_state").and_then(Value::as_str) == Some("idle"),
        "at": at,
    })
}

fn filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(on) => *on,
        Value::Number(_) => true,
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(list) => !list.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// Every process with its parent and the name of its program.
type Processes = HashMap<u32, (u32, String)>;

/// The process of agy.
fn agent() -> Option<u32> {
    pick_agent(std::process::id(), &processes().ok()?, created)
}

/// Whether `pid` started `child`, itself or through others. Both have to be running still.
pub fn started(pid: u32, child: u32) -> bool {
    processes().is_ok_and(|list| above(child, &list, created).any(|(above, _)| above == pid))
}

/// The sessions that already run in a terminal, whoever knows of them.
pub fn sessions() -> Vec<u32> {
    processes().map(|list| pick_sessions(&list, created)).unwrap_or_default()
}

fn pick_sessions(processes: &Processes, created: impl Fn(u32) -> Option<u64>) -> Vec<u32> {
    let one_of = |names: &[&str], exe: &str| names.iter().any(|name| exe.eq_ignore_ascii_case(name));
    let agents = processes.iter().filter(|(_, (_, exe))| one_of(&["claude.exe", "agy.exe"], exe));
    let mut found: Vec<u32> = agents
        .map(|(pid, _)| *pid)
        .filter(|pid| above(*pid, processes, &created).next().is_some_and(|(_, exe)| one_of(&TERMINALS, exe)))
        .collect();
    found.sort_unstable();
    found
}

fn created(pid: u32) -> Option<u64> {
    match window::life(pid) {
        Life::Running(created) => Some(created),
        Life::Gone | Life::Unknown => None,
    }
}

/// The first process above `own` that is not a shell.
fn pick_agent(own: u32, processes: &Processes, created: impl Fn(u32) -> Option<u64>) -> Option<u32> {
    let shell = |exe: &str| SHELLS.iter().any(|shell| exe.eq_ignore_ascii_case(shell));
    let first = above(own, processes, created).find(|(_, exe)| !shell(exe));
    first.map(|(pid, _)| pid)
}

/// The processes above `own` with their programs, the nearest first. Ends below the desktop, and
/// where it is not certain how it goes on.
fn above(
    own: u32,
    processes: &Processes,
    created: impl Fn(u32) -> Option<u64>,
) -> impl Iterator<Item = (u32, &str)> {
    let mut seen = HashSet::from([own]);
    let mut last = created(own).map(|time| (own, time));
    std::iter::from_fn(move || {
        let (child, child_created) = last.take()?;
        let parent = processes.get(&child)?.0;
        let exe = processes.get(&parent)?.1.as_str();
        // A parent younger than its child only took over the id of the real one.
        let time = created(parent).filter(|time| *time <= child_created)?;
        if exe.eq_ignore_ascii_case("explorer.exe") || !seen.insert(parent) {
            return None;
        }
        last = Some((parent, time));
        Some((parent, exe))
    })
}

/// Leaner than the list in `window.rs`, which also looks at every window: agy waits for this.
fn processes() -> windows::core::Result<Processes> {
    let mut list = Processes::new();
    // SAFETY: `entry` has its size set, and the snapshot is closed once.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let length = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let exe = String::from_utf16_lossy(&entry.szExeFile[..length]);
            list.insert(entry.th32ProcessID, (entry.th32ParentProcessID, exe));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    Ok(list)
}

/// `pid`: the process that the report is about, if the body does not say.
fn post(port: u16, path: &str, pid: Option<u32>, body: &str) -> io::Result<()> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT)?;
    // A hung app must not hold up whoever waits for us.
    stream.set_read_timeout(Some(TIME))?;
    let length = body.len();
    let about = pid.map(|pid| format!("{PID_HEADER}: {pid}\r\n")).unwrap_or_default();
    let request = format!(
        "POST /{path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{about}Content-Type: application/json\r\n\
         Content-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    );
    stream.write_all(request.as_bytes())?;
    // Leaving before the answer could make the server give up the request.
    stream.read_exact(&mut [0])
}

/// The process that started this one.
#[cfg(test)]
pub fn starter() -> u32 {
    processes().unwrap()[&std::process::id()].0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{parse_agy, Kind};
    use std::net::TcpListener;

    /// A `Stop` with everything agy sends.
    fn stop() -> Value {
        json!({
            "hookEventName": "Stop", "conversationId": "c", "rootConversationId": "c",
            "cwd": r"C:\x\proje", "workspacePaths": [r"C:\x\baska"], "terminationReason": "ERROR",
            "error": "gizli hata", "fullyIdle": true, "lastUserInput": "gizli istem",
            "transcriptPath": r"C:\gizli\kayit.jsonl", "artifactDirectoryPath": r"C:\gizli",
            "modelName": "gizli model",
            "toolCall": { "id": "1", "name": "ask_question", "args": { "question": "gizli soru" } },
            "result": "gizli cevap", "invocationNum": 3,
        })
    }

    #[test]
    fn only_the_needed_fields_of_a_hook_are_passed_on() {
        let report = hook_report(&stop());
        assert_eq!(report, json!({
            "hookEventName": "Stop", "conversationId": "c", "rootConversationId": "c",
            "cwd": r"C:\x\proje", "toolCall": { "name": "ask_question" },
            "terminationReason": "ERROR", "error": true, "fullyIdle": true, "invocationNum": 3,
        }));
        assert!(!report.to_string().contains("gizli"));
    }

    #[test]
    fn only_the_needed_fields_of_the_status_line_are_passed_on() {
        let input = json!({
            "conversation_id": "c", "cwd": r"C:\x\proje", "tool_confirmation_pending": true,
            "email": "gizli@example.com", "conversation_title": "gizli", "transcript_path": "gizli",
            "agent_state": "tool_use",
        });
        let report = status_report(&input, 7);
        assert_eq!(report, json!({
            "hookEventName": "StatusLine", "conversationId": "c", "cwd": r"C:\x\proje",
            "pending": true, "idle": false, "at": 7,
        }));
        let idle = json!({ "conversation_id": "c", "agent_state": "idle" });
        assert_eq!(status_report(&idle, 7)["idle"], true);
        // agy leaves the field out when nothing waits.
        assert_eq!(status_report(&json!({ "conversation_id": "c" }), 7)["pending"], false);
    }

    #[test]
    fn only_the_needed_fields_of_claude_are_passed_on() {
        let input = json!({
            "hook_event_name": "PostToolUse", "session_id": "s", "cwd": r"C:\x\proje",
            "tool_name": "Write", "tool_input": { "file_path": "a" }, "tool_response": "gizli",
            "prompt": "gizli", "transcript_path": "gizli",
        });
        assert_eq!(claude_report(&input), json!({
            "hook_event_name": "PostToolUse", "session_id": "s", "cwd": r"C:\x\proje",
            "tool_name": "Write", "tool_input": { "file_path": "a" },
        }));
    }

    #[test]
    fn nothing_that_an_event_needs_is_left_out() {
        use crate::event::{fixtures::*, parse_claude};
        for body in [
            PROMPT, STOP, STOP_BACKGROUND, PERMISSION_WRITE, PERMISSION_QUESTION, PRE_QUESTION,
            POST_WRITE, POST_QUESTION, INTERRUPT_DENIED, INTERRUPT_STOP, STOP_FAILURE, POST_FAILURE,
            SESSION_END, SUBAGENT_START, SUBAGENT_STOP,
        ] {
            let report = claude_report(&serde_json::from_slice(body).unwrap());
            assert_eq!(parse_claude(report.to_string().as_bytes()), parse_claude(body));
        }
    }

    #[test]
    fn sessions_are_found_in_terminals_only() {
        let list = tree(&[
            (2, 0, "explorer.exe"), (3, 2, "warp.exe"), (4, 3, "powershell.exe"),
            (10, 4, "Claude.exe"), (11, 10, "claude.exe"), (12, 4, "agy.exe"), (13, 4, "node.exe"),
            // The desktop app, and one whose terminal is gone.
            (20, 2, "claude.exe"), (21, 20, "claude.exe"), (22, 9, "claude.exe"),
        ]);
        assert_eq!(pick_sessions(&list, |pid| Some(pid.into())), [10, 12]);
    }

    #[test]
    fn folder_falls_back_to_the_workspace() {
        let mut input = stop();
        for empty in [json!(null), json!(""), json!(" ")] {
            input["cwd"] = empty;
            assert_eq!(hook_report(&input)["cwd"], r"C:\x\baska");
        }
        input.as_object_mut().unwrap().shift_remove("cwd");
        assert_eq!(hook_report(&input)["cwd"], r"C:\x\baska");
        input["workspacePaths"] = json!([""]);
        assert_eq!(hook_report(&input)["cwd"], Value::Null);
        input.as_object_mut().unwrap().shift_remove("workspacePaths");
        assert_eq!(hook_report(&input)["cwd"], Value::Null);
    }

    #[test]
    fn an_empty_error_is_none() {
        for (error, expected) in [
            (json!(null), false), (json!(""), false), (json!(" "), false), (json!({}), false),
            (json!([]), false), (json!(false), false), (json!("x"), true),
            (json!({ "code": 1 }), true),
        ] {
            assert_eq!(hook_report(&json!({ "error": error }))["error"], expected, "{error}");
        }
        assert_eq!(hook_report(&json!({}))["error"], false);
    }

    /// Ends with an error after its text, as a pipe that stays open would never end at all.
    struct Open<'a>(&'a [u8]);

    impl Read for Open<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            assert!(!self.0.is_empty(), "waited for more input");
            self.0.read(buffer)
        }
    }

    #[test]
    fn input_need_not_end() {
        assert_eq!(first_value(Open(br#" {"a":{"b":[1]}}"#)), Some(json!({ "a": { "b": [1] } })));
        assert_eq!(first_value(&b"{bozuk"[..]), None);
        assert_eq!(first_value(&b""[..]), None);
    }

    fn tree(list: &[(u32, u32, &str)]) -> Processes {
        list.iter().map(|(pid, parent, exe)| (*pid, (*parent, (*exe).to_owned()))).collect()
    }

    #[test]
    fn agent_is_the_first_process_above_the_shell() {
        let created = |pid: u32| Some(u64::from(pid));
        let cli = tree(&[(9, 8, "yaratik.exe"), (8, 5, "CMD.exe"), (5, 4, "agy.exe"), (4, 2, "cmd.exe"), (2, 0, "explorer.exe")]);
        assert_eq!(pick_agent(9, &cli, created), Some(5));
        for shell in ["powershell.exe", "PWSH.exe", "conhost.exe"] {
            let desktop = tree(&[(9, 8, "yaratik.exe"), (8, 7, shell), (7, 5, "cmd.exe"), (5, 2, "x.exe")]);
            assert_eq!(pick_agent(9, &desktop, created), Some(5), "{shell}");
        }
        // Started without a shell in between.
        assert_eq!(pick_agent(9, &tree(&[(9, 5, "yaratik.exe"), (5, 2, "agy.exe")]), created), Some(5));
    }

    #[test]
    fn no_agent_rather_than_a_wrong_one() {
        let chain = tree(&[(9, 8, "yaratik.exe"), (8, 5, "cmd.exe"), (5, 2, "agy.exe")]);
        // The id of the parent went to a younger process, or its age is not known.
        assert_eq!(pick_agent(9, &chain, |pid| Some(if pid == 5 { 10 } else { pid.into() })), None);
        assert_eq!(pick_agent(9, &chain, |pid| (pid != 5).then_some(1)), None);
        // Tried from a shell on the desktop, whose parent may be gone.
        let created = |pid: u32| Some(u64::from(pid));
        let shell = [(9, 8, "yaratik.exe"), (8, 2, "cmd.exe"), (2, 1, "Explorer.EXE"), (1, 0, "x.exe")];
        assert_eq!(pick_agent(9, &tree(&shell), created), None);
        assert_eq!(pick_agent(9, &tree(&shell[..2]), created), None);
        // Going round in a circle ends too.
        let circle = tree(&[(9, 8, "yaratik.exe"), (8, 9, "cmd.exe")]);
        assert_eq!(pick_agent(9, &circle, |_| Some(1)), None);
    }

    #[test]
    fn only_what_is_above_a_process_started_it() {
        let (own, parent) = (std::process::id(), starter());
        assert!(started(parent, own));
        for other in [own, 0, 4] {
            assert!(!started(other, own), "{other}");
        }
        assert!(!started(own, parent));
    }

    #[test]
    fn every_look_at_the_clock_tells_a_later_time() {
        let looks: Vec<_> = (0..100)
            .map(|_| {
                std::thread::sleep(Duration::from_micros(50));
                clock().unwrap()
            })
            .collect();
        assert!(looks.is_sorted_by(|a, b| a < b));
    }

    #[test]
    fn own_process_has_a_parent() {
        assert!(processes().unwrap().contains_key(&std::process::id()));
    }

    #[test]
    fn what_is_sent_is_understood() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut report = hook_report(&stop());
        report["pid"] = 7.into();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            let head = String::from_utf8(request).unwrap();
            let length = head.split("Content-Length: ").nth(1).unwrap().lines().next().unwrap();
            let mut body = vec![0; length.parse().unwrap()];
            stream.read_exact(&mut body).unwrap();
            stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
            (head, body)
        });
        post(port, "agy", None, &report.to_string()).unwrap();
        let (head, body) = server.join().unwrap();
        assert!(head.starts_with("POST /agy HTTP/1.1\r\n"));
        assert!(head.contains(&format!("\r\nHost: 127.0.0.1:{port}\r\n")));
        let (event, pid) = parse_agy(&body).unwrap();
        assert_eq!((event.kind, event.project.as_str(), pid), (Kind::Failed, "proje", 7));
    }
}
