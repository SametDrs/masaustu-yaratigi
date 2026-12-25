//! Local receiver for agent hooks. It only observes: every accepted request gets `200 {}`.

use crate::event::{parse_agy, parse_claude, Agent, Event};
use crate::relay;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
    TCP_TABLE_OWNER_PID_CONNECTIONS,
};
use windows::Win32::Networking::WinSock::AF_INET;

pub const PORT: u16 = 47831;
/// Names the process of Claude Code when `relay.rs` speaks for it.
pub const PID_HEADER: &str = "Yaratik-Pid";
/// `PostToolUse` repeats the input and can add the whole edited file. Losing one leaves its session
/// waiting, so the limit is far above any real body.
const BODY_LIMIT: usize = 64 * 1024 * 1024;

type Sender = mpsc::Sender<(Event, Option<u32>)>;
type Shared = (Sender, u16, Arc<Heard>);

/// When each source was last heard from. Only the time, and only in memory. Atomic, so that noting
/// it never makes a hook wait.
pub struct Heard {
    start: Instant,
    /// Milliseconds after `start`, plus one: 0 is never.
    claude: AtomicU64,
    agy: AtomicU64,
}

impl Default for Heard {
    fn default() -> Self {
        Self { start: Instant::now(), claude: AtomicU64::new(0), agy: AtomicU64::new(0) }
    }
}

impl Heard {
    fn last(&self, agent: Agent) -> &AtomicU64 {
        match agent {
            Agent::Claude => &self.claude,
            Agent::Agy => &self.agy,
        }
    }

    fn note(&self, agent: Agent) {
        self.note_at(agent, self.start.elapsed());
    }

    /// Two at once may come in either order; the later time stays.
    fn note_at(&self, agent: Agent, now: Duration) {
        self.last(agent).fetch_max(now.as_millis() as u64 + 1, Relaxed);
    }

    /// Whole seconds since the last event, `None` if there was none.
    pub fn ago(&self, agent: Agent) -> Option<u64> {
        self.ago_at(agent, self.start.elapsed())
    }

    fn ago_at(&self, agent: Agent, now: Duration) -> Option<u64> {
        let at = self.last(agent).load(Relaxed).checked_sub(1)?;
        Some((now.as_millis() as u64).saturating_sub(at) / 1000)
    }
}

/// Listens on `127.0.0.1:port`. Fails if the port is taken.
pub async fn serve(port: u16, tx: Sender, heard: Arc<Heard>) -> std::io::Result<()> {
    serve_on(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?, tx, heard).await
}

async fn serve_on(listener: TcpListener, tx: Sender, heard: Arc<Heard>) -> std::io::Result<()> {
    let port = listener.local_addr()?.port();
    let app = Router::new()
        .route("/claude", post(claude))
        .route("/agy", post(agy))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(port, local_only))
        .with_state((tx, port, heard));
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await
}

/// Keeps web pages out: browsers send `Origin`, and DNS rebinding shows up in `Host`.
async fn local_only(State(port): State<u16>, request: Request, next: Next) -> Response {
    let headers: &HeaderMap = request.headers();
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    let local = host.is_some_and(|host| {
        host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
    });
    if !local || headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

/// Told by `relay.rs`, or by Claude Code itself with the hooks of versions before 0.4.0.
async fn claude(
    State((tx, port, heard)): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    if let Some(event) = body.ok().and_then(|body| parse_claude(&body)) {
        // Looked up before replying, while the client's socket surely exists.
        let pid = match headers.get(PID_HEADER) {
            None => client_pid(peer.port(), port),
            Some(told) => {
                let told = told.to_str().ok().and_then(|pid| pid.parse().ok());
                let Some(pid) = told else { return passive() };
                if !speaks_for(pid, peer.port(), port).await {
                    return passive();
                }
                Some(pid)
            }
        };
        heard.note(Agent::Claude);
        // A full channel drops the event: the hook must never wait for us.
        let _ = tx.try_send((event, pid));
    }
    passive()
}

/// Told by `relay.rs`, which is gone in a moment, so the body names the process of agy. The relay
/// still waits for the reply, and nobody can speak for a process that did not start it.
async fn agy(
    State((tx, port, heard)): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    if let Some((event, pid)) = body.ok().and_then(|body| parse_agy(&body)) {
        if speaks_for(pid, peer.port(), port).await {
            heard.note(Agent::Agy);
            let _ = tx.try_send((event, Some(pid)));
        }
    }
    passive()
}

/// Whether the client was started by `pid`. Walks all processes, so not on the threads that answer
/// the other hooks.
async fn speaks_for(pid: u32, client_port: u16, server_port: u16) -> bool {
    let check = move || {
        client_pid(client_port, server_port).is_some_and(|client| relay::started(pid, client))
    };
    tokio::task::spawn_blocking(check).await.unwrap_or(false)
}

/// The answer without an opinion.
fn passive() -> Response {
    ([(header::CONTENT_TYPE, "application/json")], "{}").into_response()
}

/// The process owning the client end of a loopback connection.
fn client_pid(client_port: u16, server_port: u16) -> Option<u32> {
    // Ports are stored in network byte order in the low 16 bits.
    let port = |raw: u32| u16::from_be(raw as u16);
    let loopback = u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets());
    let mut size = 0u32;
    // `u32` storage keeps the table aligned.
    let mut buffer: Vec<u32> = Vec::new();
    // The table can grow between the size query and the read, so retry a few times.
    for _ in 0..4 {
        let table = (!buffer.is_empty()).then(|| buffer.as_mut_ptr().cast());
        // SAFETY: `table` is null or points to at least `size` writable bytes.
        let status = unsafe {
            GetExtendedTcpTable(
                table,
                &mut size,
                false,
                u32::from(AF_INET.0),
                TCP_TABLE_OWNER_PID_CONNECTIONS,
                0,
            )
        };
        if status == 0 && !buffer.is_empty() {
            let table = buffer.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
            // SAFETY: on success the buffer holds a count followed by that many rows.
            let rows: &[MIB_TCPROW_OWNER_PID] = unsafe {
                std::slice::from_raw_parts(
                    std::ptr::addr_of!((*table).table).cast(),
                    (*table).dwNumEntries as usize,
                )
            };
            return rows
                .iter()
                .find(|row| {
                    row.dwLocalAddr == loopback
                        && port(row.dwLocalPort) == client_port
                        && port(row.dwRemotePort) == server_port
                })
                .map(|row| row.dwOwningPid)
                .filter(|pid| *pid != 0);
        }
        buffer = vec![0; (size as usize).div_ceil(4)];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Kind;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use tokio::runtime::Runtime;

    const VALID: &str = r#"{"session_id":"s","cwd":"C:\\x\\sbypass","hook_event_name":"UserPromptSubmit"}"#;

    type Events = mpsc::Receiver<(Event, Option<u32>)>;

    /// A server on a free port, so a running app or spike listener is never disturbed.
    fn start(capacity: usize) -> (Runtime, u16, Events) {
        let (runtime, port, rx, _) = start_heard(capacity);
        (runtime, port, rx)
    }

    fn start_heard(capacity: usize) -> (Runtime, u16, Events, Arc<Heard>) {
        let runtime = Runtime::new().unwrap();
        let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel(capacity);
        let heard = Arc::new(Heard::default());
        runtime.spawn(serve_on(listener, tx, heard.clone()));
        (runtime, port, rx, heard)
    }

    fn post(port: u16, host: &str, extra: &str, body: &str) -> (u16, String) {
        post_to("claude", port, host, extra, body)
    }

    fn post_to(path: &str, port: u16, host: &str, extra: &str, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        write!(
            stream,
            "POST /{path} HTTP/1.1\r\nHost: {host}\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let status = response.split(' ').nth(1).unwrap().parse().unwrap();
        let body = response.split_once("\r\n\r\n").unwrap().1.to_owned();
        (status, body)
    }

    #[test]
    fn valid_event_is_forwarded() {
        let (_runtime, port, mut rx) = start(4);
        for host in [format!("127.0.0.1:{port}"), format!("localhost:{port}")] {
            assert_eq!(post(port, &host, "", VALID), (200, "{}".into()));
            let (event, pid) = rx.try_recv().expect("event is queued before the reply");
            assert_eq!(event.kind, Kind::Working);
            assert_eq!(event.project, "sbypass");
            assert_eq!(pid, Some(std::process::id()));
        }
    }

    /// An event of agy that says it comes from `pid`.
    fn from_agy(pid: u32) -> String {
        format!(r#"{{"pid":{pid},"hookEventName":"PreInvocation","conversationId":"c","cwd":"C:\\x\\proje"}}"#)
    }

    #[test]
    fn agy_event_names_its_own_process() {
        let (_runtime, port, mut rx) = start(4);
        let host = format!("127.0.0.1:{port}");
        // Whatever runs this test stands in for agy.
        let agy = relay::starter();
        let body = from_agy(agy);
        assert_eq!(post_to("agy", port, &host, "", &body), (200, "{}".into()));
        let (event, pid) = rx.try_recv().unwrap();
        assert_eq!((event.kind, event.session.as_str(), pid), (Kind::Working, "agy:c", Some(agy)));
        // Without it the event is dropped, not given that of the sender. The same goes for a process
        // that did not start the sender.
        let without = body.replace(&format!("\"pid\":{agy},"), "");
        assert_ne!(without, body);
        for body in [&without, &from_agy(std::process::id()), &from_agy(4), "{not json", VALID] {
            assert_eq!(post_to("agy", port, &host, "", body), (200, "{}".into()));
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn relayed_claude_event_names_its_own_process() {
        let (_runtime, port, mut rx) = start(4);
        let host = format!("127.0.0.1:{port}");
        let claude = relay::starter();
        let from = |pid: &str| post(port, &host, &format!("{PID_HEADER}: {pid}\r\n"), VALID);
        assert_eq!(from(&claude.to_string()), (200, "{}".into()));
        assert_eq!(rx.try_recv().unwrap().1, Some(claude));
        // Not a process that started the sender.
        for wrong in ["4", "x", &std::process::id().to_string()] {
            assert_eq!(from(wrong), (200, "{}".into()));
            assert!(rx.try_recv().is_err(), "{wrong}");
        }
    }

    /// Which of Claude and agy was heard from.
    fn both(heard: &Heard) -> (bool, bool) {
        (heard.ago(Agent::Claude).is_some(), heard.ago(Agent::Agy).is_some())
    }

    #[test]
    fn only_accepted_events_are_heard() {
        let (_runtime, port, _rx, heard) = start_heard(1);
        let host = format!("127.0.0.1:{port}");
        let agy = from_agy(relay::starter());
        assert_eq!(post(port, &host, "", "{not json").0, 200);
        assert_eq!(post(port, &host, "Origin: null\r\n", VALID).0, 403);
        // Not from the process it names.
        assert_eq!(post_to("agy", port, &host, "", &from_agy(4)).0, 200);
        assert_eq!(both(&heard), (false, false));
        assert_eq!(post_to("agy", port, &host, "", &agy), (200, "{}".into()));
        assert_eq!(both(&heard), (false, true));
        // The channel is full by now, but Claude did reach us.
        assert_eq!(post(port, &host, "", VALID), (200, "{}".into()));
        assert_eq!(both(&heard), (true, true));
    }

    #[test]
    fn time_since_an_event_is_in_whole_seconds() {
        let (heard, ms) = (Heard::default(), Duration::from_millis);
        let ago = |now| heard.ago_at(Agent::Claude, ms(now));
        assert_eq!(ago(5000), None);
        heard.note_at(Agent::Claude, ms(0));
        assert_eq!((ago(0), ago(999), ago(1000)), (Some(0), Some(0), Some(1)));
        heard.note_at(Agent::Claude, ms(60_500));
        // One that was overtaken.
        heard.note_at(Agent::Claude, ms(60_400));
        assert_eq!((ago(61_499), ago(61_500), ago(7_260_500)), (Some(0), Some(1), Some(7200)));
        // Asked just before the event came.
        assert_eq!(ago(60_000), Some(0));
        assert_eq!(heard.ago_at(Agent::Agy, ms(60_500)), None);
    }

    #[test]
    fn agy_is_as_local_as_claude() {
        let (_runtime, port, mut rx) = start(4);
        let host = format!("127.0.0.1:{port}");
        let body = from_agy(relay::starter());
        assert_eq!(post_to("agy", port, &host, "Origin: http://example.com\r\n", &body).0, 403);
        assert_eq!(post_to("agy", port, "example.com", "", &body).0, 403);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn bad_json_returns_200_and_empty_object() {
        let (_runtime, port, mut rx) = start(4);
        let host = format!("127.0.0.1:{port}");
        assert_eq!(post(port, &host, "", "{not json"), (200, "{}".into()));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn full_channel_drops_the_event_and_still_replies() {
        let (_runtime, port, mut rx) = start(1);
        let host = format!("127.0.0.1:{port}");
        for _ in 0..2 {
            assert_eq!(post(port, &host, "", VALID), (200, "{}".into()));
        }
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn large_answer_is_forwarded() {
        let (_runtime, port, mut rx) = start(4);
        let host = format!("127.0.0.1:{port}");
        let body = format!(
            r#"{{"session_id":"s","hook_event_name":"PostToolUse","tool_name":"Write","tool_input":{{}},"tool_response":"{}"}}"#,
            "x".repeat(6 * 1024 * 1024)
        );
        assert_eq!(post(port, &host, "", &body), (200, "{}".into()));
        assert!(matches!(rx.try_recv().unwrap().0.kind, Kind::ToolDone { .. }));
    }

    #[test]
    fn oversized_body_is_dropped_and_still_replies() {
        let (_runtime, port, mut rx) = start(4);
        let host = format!("127.0.0.1:{port}");
        assert_eq!(post(port, &host, "", &" ".repeat(BODY_LIMIT + 1)), (200, "{}".into()));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn origin_header_is_rejected() {
        let (_runtime, port, mut rx) = start(4);
        let host = format!("127.0.0.1:{port}");
        for origin in ["Origin: http://example.com\r\n", "Origin: null\r\n"] {
            assert_eq!(post(port, &host, origin, VALID).0, 403);
        }
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn foreign_host_is_rejected() {
        let (_runtime, port, mut rx) = start(4);
        for host in ["example.com".to_owned(), "127.0.0.1".to_owned(), format!("evil.test:{port}")] {
            assert_eq!(post(port, &host, "", VALID).0, 403);
        }
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn busy_port_returns_error() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let (tx, _rx) = mpsc::channel(1);
        assert!(Runtime::new().unwrap().block_on(serve(port, tx, Arc::default())).is_err());
    }
}
