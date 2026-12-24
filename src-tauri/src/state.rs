use crate::event::{Agent, Event, Kind};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const CENTER_AFTER: Duration = Duration::from_secs(20);
const PAUSE_AFTER: Duration = Duration::from_secs(60);
const QUESTION_TOOL: &str = "AskUserQuestion";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mood {
    Sleep,
    Work,
    Wait,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Calm,
    Bubble,
    Center,
    Pause,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub agent: Agent,
    pub mood: Mood,
    pub stage: Stage,
    pub text: String,
    pub session: Option<String>,
}

enum Phase {
    Idle,
    Working,
    /// Unanswered requests as (tool, input), oldest first. Never empty.
    Waiting(Vec<(String, Value)>),
    Done { took: Option<Duration> },
    Failed,
}

struct Session {
    agent: Agent,
    project: String,
    phase: Phase,
    /// When the current alert started.
    since: Instant,
    /// When the current turn started, if we saw it start.
    started: Option<Instant>,
    seen: bool,
}

impl Session {
    fn enter(&mut self, phase: Phase, now: Instant) {
        self.phase = phase;
        self.since = now;
        self.seen = false;
    }

    /// Back to work, keeping the start of the turn.
    fn work(&mut self, now: Instant) {
        self.started.get_or_insert(now);
        self.enter(Phase::Working, now);
    }
}

#[derive(Default)]
pub struct State {
    sessions: HashMap<String, Session>,
}

impl State {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply(&mut self, e: Event, now: Instant) {
        if e.kind == Kind::Closed {
            self.sessions.remove(&e.session);
            return;
        }
        let known = self.sessions.contains_key(&e.session);
        let session = self.sessions.entry(e.session).or_insert_with(|| Session {
            agent: e.agent,
            project: String::new(),
            phase: Phase::Idle,
            since: now,
            started: None,
            seen: false,
        });
        session.project = e.project;
        match e.kind {
            Kind::Working => session.work(now),
            Kind::Waiting { tool, input } => {
                if let Phase::Waiting(pending) = &mut session.phase {
                    // A question arrives twice (PreToolUse, PermissionRequest): same alert.
                    if !pending.iter().any(|(t, i)| *t == tool && *i == input) {
                        pending.push((tool, input));
                        if session.seen {
                            session.since = now;
                            session.seen = false;
                        }
                    }
                } else {
                    session.enter(Phase::Waiting(vec![(tool, input)]), now);
                }
            }
            Kind::ToolDone { tool, input } => match &mut session.phase {
                Phase::Waiting(pending) => {
                    // The answer to a question is added to its input, so match by name only.
                    let answered = pending.iter().position(|(t, i)| {
                        *t == tool && (tool == QUESTION_TOOL || *i == input)
                    });
                    if let Some(index) = answered {
                        pending.remove(index);
                        if pending.is_empty() {
                            session.work(now);
                        }
                    }
                }
                // First event of a session that was already running when we started.
                Phase::Idle if !known => session.work(now),
                _ => {}
            },
            Kind::Done { background: true } => {
                // A background agent may still be waiting for an answer.
                if !matches!(session.phase, Phase::Waiting(_)) {
                    session.work(now);
                }
            }
            Kind::Done { background: false } => {
                if !matches!(session.phase, Phase::Done { .. } | Phase::Failed) {
                    let took = session.started.take().map(|start| now.duration_since(start));
                    session.enter(Phase::Done { took }, now);
                }
            }
            Kind::Failed => {
                if !matches!(session.phase, Phase::Failed) {
                    session.started = None;
                    session.enter(Phase::Failed, now);
                }
            }
            Kind::Interrupted => {
                session.started = None;
                session.enter(Phase::Idle, now);
            }
            Kind::Closed => {}
        }
    }

    /// The user has looked at this session: stop nudging for its current alert.
    pub fn seen(&mut self, session: &str) {
        if let Some(session) = self.sessions.get_mut(session) {
            session.seen = true;
        }
    }

    pub fn view(&self, now: Instant) -> View {
        // Lowest rank wins, then the oldest, then the id so ties are stable.
        let best = self
            .sessions
            .iter()
            .filter_map(|(id, s)| {
                let rank = match (&s.phase, s.seen) {
                    (Phase::Waiting(_), false) => 0,
                    (Phase::Done { .. } | Phase::Failed, false) => 1,
                    (Phase::Waiting(_), true) => 2,
                    (Phase::Working, _) => 3,
                    _ => return None,
                };
                Some(((rank, s.since, id), s))
            })
            .min_by_key(|(key, _)| *key);
        let Some(((_, _, id), s)) = best else {
            return View {
                agent: Agent::Claude,
                mood: Mood::Sleep,
                stage: Stage::Calm,
                text: String::new(),
                session: None,
            };
        };
        let age = now.saturating_duration_since(s.since);
        let nudge = if age >= CENTER_AFTER { Stage::Center } else { Stage::Bubble };
        let project = &s.project;
        let (mood, mut stage, mut text) = match &s.phase {
            Phase::Waiting(pending) => {
                let stage = if age >= PAUSE_AFTER { Stage::Pause } else { nudge };
                let what = match pending.first() {
                    Some((tool, _)) if tool == QUESTION_TOOL => "sana soru sordu",
                    _ => "onay bekliyor",
                };
                (Mood::Wait, stage, format!("{project}: {what}"))
            }
            Phase::Done { took } => {
                let minutes = took.map_or(0, |took| took.as_secs() / 60);
                let text = if minutes > 0 {
                    format!("{project} bitti, {minutes} dk")
                } else {
                    format!("{project} bitti")
                };
                (Mood::Done, nudge, text)
            }
            Phase::Failed => (Mood::Done, nudge, format!("{project} hata verdi")),
            Phase::Working | Phase::Idle => (Mood::Work, Stage::Calm, String::new()),
        };
        if s.seen {
            stage = Stage::Calm;
            text.clear();
        }
        View { agent: s.agent, mood, stage, text, session: Some(id.clone()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::fixtures::*;
    use crate::event::{parse_claude, Agent, Event, Kind};
    use serde_json::{json, Value};
    use std::time::{Duration, Instant};

    fn event(session: &str, kind: Kind) -> Event {
        Event { agent: Agent::Claude, session: session.into(), project: "sbypass".into(), kind }
    }
    fn waiting(tool: &str, input: Value) -> Kind {
        Kind::Waiting { tool: tool.into(), input }
    }
    fn tool_done(tool: &str, input: Value) -> Kind {
        Kind::ToolDone { tool: tool.into(), input }
    }
    fn done() -> Kind {
        Kind::Done { background: false }
    }
    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }
    fn check(state: &State, now: Instant, mood: Mood, stage: Stage) {
        let view = state.view(now);
        assert_eq!((view.mood, view.stage), (mood, stage));
    }
    fn replay(state: &mut State, now: Instant, body: &[u8]) {
        state.apply(parse_claude(body).expect("fixture must parse"), now);
    }

    #[test]
    fn waiting_stages() {
        let t = Instant::now();
        let mut s = State::new();
        check(&s, t, Mood::Sleep, Stage::Calm);
        s.apply(event("a", waiting("Bash", json!({}))), t);
        for (at, stage) in [(0, Stage::Bubble), (19, Stage::Bubble), (20, Stage::Center), (59, Stage::Center), (60, Stage::Pause)] {
            check(&s, t + secs(at), Mood::Wait, stage);
        }
        let view = s.view(t);
        assert_eq!(view.text, "sbypass: onay bekliyor");
        assert_eq!(view.session.as_deref(), Some("a"));
    }

    #[test]
    fn question_text() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("AskUserQuestion", json!({}))), t);
        assert_eq!(s.view(t).text, "sbypass: sana soru sordu");
    }

    #[test]
    fn done_never_pauses() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", Kind::Working), t);
        s.apply(event("a", done()), t + secs(240));
        check(&s, t + secs(240), Mood::Done, Stage::Bubble);
        check(&s, t + secs(840), Mood::Done, Stage::Center);
        assert_eq!(s.view(t + secs(840)).text, "sbypass bitti, 4 dk");

        let mut short = State::new();
        short.apply(event("b", Kind::Working), t);
        short.apply(event("b", done()), t + secs(59));
        assert_eq!(short.view(t + secs(59)).text, "sbypass bitti");
    }

    #[test]
    fn failed_text() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", Kind::Failed), t);
        assert_eq!(s.view(t).text, "sbypass hata verdi");
        check(&s, t, Mood::Done, Stage::Bubble);
        check(&s, t + secs(20), Mood::Done, Stage::Center);
        check(&s, t + secs(600), Mood::Done, Stage::Center);
    }

    #[test]
    fn parallel_tool_keeps_waiting() {
        let t = Instant::now();
        let mut s = State::new();
        let bash = json!({"command": "x"});
        s.apply(event("a", waiting("Bash", bash.clone())), t);
        s.apply(event("a", tool_done("Read", json!({"file_path": "x"}))), t);
        s.apply(event("a", tool_done("Bash", json!({"command": "y"}))), t);
        check(&s, t, Mood::Wait, Stage::Bubble);
        s.apply(event("a", tool_done("Bash", bash)), t);
        check(&s, t, Mood::Work, Stage::Calm);
    }

    #[test]
    fn two_pending_tools_need_both_answers() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s.apply(event("a", waiting("Write", json!(2))), t + secs(5));
        s.apply(event("a", tool_done("Bash", json!(1))), t + secs(20));
        check(&s, t + secs(20), Mood::Wait, Stage::Center);
        s.apply(event("a", tool_done("Write", json!(2))), t + secs(21));
        check(&s, t + secs(21), Mood::Work, Stage::Calm);
    }

    #[test]
    fn question_events_are_one_alert() {
        let t = Instant::now();
        let mut s = State::new();
        replay(&mut s, t, PRE_QUESTION);
        replay(&mut s, t + secs(10), PERMISSION_QUESTION);
        check(&s, t + secs(20), Mood::Wait, Stage::Center);
        replay(&mut s, t + secs(21), POST_QUESTION);
        check(&s, t + secs(21), Mood::Work, Stage::Calm);
    }

    #[test]
    fn question_answer_clears_waiting() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("AskUserQuestion", json!({"questions": []}))), t);
        let answered = json!({"questions": [], "answers": {}, "annotations": {}});
        s.apply(event("a", tool_done("AskUserQuestion", answered)), t);
        check(&s, t, Mood::Work, Stage::Calm);
    }

    #[test]
    fn repeated_done_is_ignored() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", Kind::Working), t);
        s.apply(event("a", done()), t + secs(120));
        s.apply(event("a", done()), t + secs(200));
        check(&s, t + secs(140), Mood::Done, Stage::Center);
        assert_eq!(s.view(t + secs(200)).text, "sbypass bitti, 2 dk");
        s.seen("a");
        s.apply(event("a", done()), t + secs(201));
        check(&s, t + secs(201), Mood::Sleep, Stage::Calm);
    }

    #[test]
    fn background_stop_is_work() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", Kind::Done { background: true }), t);
        check(&s, t + secs(600), Mood::Work, Stage::Calm);
    }

    #[test]
    fn background_stop_keeps_waiting() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!({}))), t);
        s.apply(event("a", Kind::Done { background: true }), t);
        check(&s, t, Mood::Wait, Stage::Bubble);
    }

    #[test]
    fn interrupt_is_calm() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!({}))), t);
        s.apply(event("a", Kind::Interrupted), t);
        check(&s, t + secs(60), Mood::Sleep, Stage::Calm);
    }

    #[test]
    fn closed_removes_session() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!({}))), t);
        s.apply(event("a", Kind::Closed), t);
        check(&s, t + secs(60), Mood::Sleep, Stage::Calm);
        assert_eq!(s.view(t).session, None);
    }

    #[test]
    fn seen_silences() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s.seen("a");
        check(&s, t + secs(60), Mood::Wait, Stage::Calm);
        s.apply(event("a", waiting("Bash", json!(2))), t + secs(100));
        check(&s, t + secs(100), Mood::Wait, Stage::Bubble);
        check(&s, t + secs(120), Mood::Wait, Stage::Center);
    }

    #[test]
    fn waiting_beats_done() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("d", done()), t);
        s.apply(event("old", waiting("Bash", json!({}))), t + secs(1));
        s.apply(event("new", waiting("Bash", json!({}))), t + secs(2));
        assert_eq!(s.view(t + secs(3)).session.as_deref(), Some("old"));
        s.seen("old");
        assert_eq!(s.view(t + secs(3)).session.as_deref(), Some("new"));
        s.seen("new");
        assert_eq!(s.view(t + secs(3)).session.as_deref(), Some("d"));
    }

    #[test]
    fn view_serializes_lowercase() {
        let view = State::new().view(Instant::now());
        let value = serde_json::to_value(view).unwrap();
        assert_eq!(value["agent"], "claude");
        assert_eq!(value["mood"], "sleep");
        assert_eq!(value["stage"], "calm");
    }

    #[test]
    fn sequence_approve() {
        let t = Instant::now();
        let mut s = State::new();
        replay(&mut s, t, PROMPT);
        check(&s, t, Mood::Work, Stage::Calm);
        replay(&mut s, t, PERMISSION_WRITE);
        check(&s, t, Mood::Wait, Stage::Bubble);
        replay(&mut s, t + secs(5), POST_WRITE);
        check(&s, t + secs(5), Mood::Work, Stage::Calm);
        replay(&mut s, t + secs(8), STOP);
        check(&s, t + secs(8), Mood::Done, Stage::Bubble);
    }

    #[test]
    fn sequence_deny() {
        let t = Instant::now();
        let mut s = State::new();
        replay(&mut s, t, PROMPT);
        replay(&mut s, t, PERMISSION_WRITE);
        replay(&mut s, t + secs(5), INTERRUPT_DENIED);
        check(&s, t + secs(60), Mood::Sleep, Stage::Calm);
    }

    #[test]
    fn sequence_question() {
        let t = Instant::now();
        let mut s = State::new();
        replay(&mut s, t, PROMPT);
        replay(&mut s, t, PRE_QUESTION);
        replay(&mut s, t, PERMISSION_QUESTION);
        check(&s, t, Mood::Wait, Stage::Bubble);
        replay(&mut s, t + secs(5), POST_QUESTION);
        check(&s, t + secs(5), Mood::Work, Stage::Calm);
        replay(&mut s, t + secs(8), STOP);
        check(&s, t + secs(8), Mood::Done, Stage::Bubble);
    }

    #[test]
    fn sequence_background_agent() {
        let t = Instant::now();
        let mut s = State::new();
        replay(&mut s, t, PROMPT);
        replay(&mut s, t + secs(10), STOP_BACKGROUND);
        check(&s, t + secs(10), Mood::Work, Stage::Calm);
        replay(&mut s, t + secs(120), PROMPT);
        replay(&mut s, t + secs(130), STOP);
        check(&s, t + secs(130), Mood::Done, Stage::Bubble);
        assert_eq!(s.view(t + secs(130)).text, "sbypass bitti, 2 dk");
    }

    #[test]
    fn sequence_double_stop() {
        let t = Instant::now();
        let mut s = State::new();
        replay(&mut s, t, PROMPT);
        replay(&mut s, t + secs(10), STOP);
        replay(&mut s, t + Duration::from_millis(12_300), STOP);
        check(&s, t + secs(30), Mood::Done, Stage::Center);
    }

    #[test]
    fn sequence_interrupt_after_stop() {
        let t = Instant::now();
        let mut s = State::new();
        replay(&mut s, t, PROMPT);
        replay(&mut s, t + secs(10), STOP);
        replay(&mut s, t + secs(12), INTERRUPT_STOP);
        check(&s, t + secs(30), Mood::Sleep, Stage::Calm);
    }
}
