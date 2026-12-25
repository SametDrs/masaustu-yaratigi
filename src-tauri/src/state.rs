use crate::event::{Agent, Event, Kind};
use crate::settings::Patience;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const QUESTION_TOOL: &str = "AskUserQuestion";
/// Longest tool name shown in the bubble, in characters.
const TOOL_CHARS: usize = 40;
/// A subagent this old is taken to be gone: an interrupted one may never report its end.
const HELPER_LIFE: Duration = Duration::from_secs(2 * 60 * 60);
/// A turn of agy that is silent for this long is taken to be over: not every end is reported.
const SILENCE: Duration = Duration::from_secs(30 * 60);
/// An approval that agy's status line reports this soon after the answer or the end of a turn may be
/// a late word.
const LATE: Duration = Duration::from_secs(2);
/// A question of agy is taken to be gone once its status line has called agy idle for this long. Not
/// sooner: it is not certain that agy never calls itself so while a question is open.
const IDLE: Duration = Duration::from_secs(5 * 60);

/// The tool name as the bubble shows it; may be empty.
fn tool_label(tool: &str) -> String {
    // MCP tools are `mcp__server__tool`.
    let name = match tool.strip_prefix("mcp__") {
        Some(rest) => rest.rsplit("__").next().unwrap_or_default(),
        None => tool,
    };
    let words = name.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty());
    let line = words.collect::<Vec<_>>().join(" ");
    line.chars().take(TOOL_CHARS).collect::<String>().trim_end().to_owned()
}

/// When an unanswered alert reaches each stage, in seconds, latest first.
const STAGES: [(f64, Stage); 5] = [
    (40.0, Stage::Sulk),
    (30.0, Stage::Pause),
    (20.0, Stage::Flushed),
    (15.0, Stage::Impatient),
    (10.0, Stage::Center),
];

/// A job shorter than this, in seconds, is only worth a bubble.
const SHORT_JOB: f64 = 30.0;

/// The longest an alert lingers at its bubble while the user is busy at the computer, and while the
/// window of its session is in view. In seconds from its start, so together never longer either.
const LINGER_BUSY: f64 = 120.0;
const LINGER_IN_VIEW: f64 = 30.0;
/// Input older than this, in seconds, no longer shows that the user is busy at the computer.
const RECENT: f64 = 10.0;

/// An unknown duration counts as long.
fn is_short(took: Option<Duration>, speed: f64) -> bool {
    took.is_some_and(|took| took < Duration::from_secs_f64(SHORT_JOB / speed))
}

/// Kademe sürelerinin böleni. Debug derlemede `YARATIK_HIZ=2` bütün süreleri yarıya indirir.
fn speed() -> f64 {
    #[cfg(debug_assertions)]
    {
        static SPEED: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
        return *SPEED.get_or_init(|| {
            let value = std::env::var("YARATIK_HIZ").ok().and_then(|v| v.trim().parse().ok());
            value.filter(|speed| (0.01..=1000.0).contains(speed)).unwrap_or(1.0)
        });
    }
    #[cfg(not(debug_assertions))]
    1.0
}

fn stage_at(age: Duration, speed: f64) -> Stage {
    STAGES
        .iter()
        .find(|(after, _)| age >= Duration::from_secs_f64(after / speed))
        .map_or(Stage::Bubble, |(_, stage)| *stage)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mood {
    Sleep,
    Work,
    Wait,
    Done,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Calm,
    Bubble,
    Center,
    Impatient,
    Flushed,
    /// Frowns. A request also pauses the video from here on; "done" and "failed" never do.
    Pause,
    Sulk,
}

/// Whether an alert lingers at its bubble because the user is not absorbed. Once only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Linger {
    NotYet,
    On,
    Over,
    /// It left the bubble without having lingered.
    Missed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub agent: Agent,
    pub mood: Mood,
    pub stage: Stage,
    pub text: String,
    /// The alert on screen is a question, not a permission request.
    pub question: bool,
    pub session: Option<String>,
    /// Tells one alert from another, so the page knocks once for each. Zero when calm.
    pub alert: u64,
}

/// What a session is doing, as the card tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Approval,
    Question,
    Done,
    Failed,
    Working,
    Idle,
}

/// A row of the card. Never a command, an input or a path.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listed {
    pub session: String,
    pub project: String,
    pub status: Status,
    /// How long it has been waiting or working; `None` for the rest.
    pub seconds: Option<u64>,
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
    linger: Linger,
    /// What the stage times count from: the start of the alert, or the end of its lingering.
    from: Instant,
    /// Number of the current alert.
    alert: u64,
    /// Number of the alert that began the current wait for an answer, or the last such.
    wait: u64,
    /// When that wait began.
    waited: Instant,
    /// When the current turn started, if we saw it start.
    started: Option<Instant>,
    seen: bool,
    /// Running subagents by id, with when each started.
    helpers: HashMap<String, Instant>,
    /// The last word of agy's status line: when it came, by its own clock, and whether an approval
    /// is open. Any other event since makes that a no.
    approval: (bool, u64),
    /// When an event ended a wait or an open approval. `None` once the status line has said so too.
    answered: Option<Instant>,
    /// Since when the status line calls agy idle, if no other event came after.
    idle: Option<Instant>,
    /// The turn is over but for tasks in the background, whose end will wake agy up.
    background: bool,
}

impl Session {
    /// Whether agy waits for an approval. Like its status line, that names no tool.
    fn awaits_approval(&self) -> bool {
        let Phase::Waiting(pending) = &self.phase else { return false };
        self.agent == Agent::Agy && pending.iter().all(|(tool, _)| tool.is_empty())
    }

    /// Follows agy's status line, which only tells how things are: an alert is raised once, when an
    /// approval opens, and is answered when that one closes.
    fn approval(&mut self, pending: bool, at: u64, known: bool, now: Instant, alert: u64) {
        let (before, last) = self.approval;
        // Overtaken by a newer one on its way.
        if at <= last {
            return;
        }
        self.approval = (pending, at);
        if !pending {
            self.answered = None;
        }
        match self.phase {
            Phase::Waiting(_) if !pending && self.awaits_approval() => self.work(now, alert),
            // A question is told by its own hook, and an approval is told already.
            Phase::Waiting(_) => {}
            _ if !pending => {}
            // `State::settle` raises it if it stays.
            Phase::Working if self.just_answered(now) => {}
            Phase::Working => self.await_approval(now, alert),
            _ if before => {}
            _ if known && now.saturating_duration_since(self.since) < LATE => {}
            _ => self.await_approval(now, alert),
        }
    }

    /// Whether what the status line says may still be about the approval that was answered.
    fn just_answered(&self, now: Instant) -> bool {
        self.answered.is_some_and(|at| now.saturating_duration_since(at) < LATE)
    }

    /// An event other than from the status line: what that said before is out of date.
    fn hooked(&mut self, now: Instant) {
        if self.approval.0 || matches!(self.phase, Phase::Waiting(_)) {
            self.answered = Some(now);
        }
        self.approval.0 = false;
        self.idle = None;
    }

    fn await_approval(&mut self, now: Instant, alert: u64) {
        self.enter(Phase::Waiting(vec![(String::new(), Value::Null)]), now, alert);
        (self.wait, self.waited) = (alert, now);
    }

    fn enter(&mut self, phase: Phase, now: Instant, alert: u64) {
        self.phase = phase;
        self.alert_anew(now, alert);
    }

    fn alert_anew(&mut self, now: Instant, alert: u64) {
        self.since = now;
        self.linger = Linger::NotYet;
        self.from = now;
        self.alert = alert;
        self.seen = false;
    }

    /// Back to work, keeping the start of the turn.
    fn work(&mut self, now: Instant, alert: u64) {
        self.started.get_or_insert(now);
        self.enter(Phase::Working, now, alert);
    }

    fn alerting(&self) -> bool {
        !self.seen && matches!(self.phase, Phase::Waiting(_) | Phase::Done { .. } | Phase::Failed)
    }

    fn lingering(&self) -> bool {
        self.alerting() && self.linger == Linger::On
    }

    /// Whether the alert, if there is one, never gets past its bubble.
    fn minor(&self) -> bool {
        matches!(self.phase, Phase::Done { took } if is_short(took, speed()))
    }
}

#[derive(Default)]
pub struct State {
    sessions: HashMap<String, Session>,
    /// Counts events; an alert is numbered after the event that started it.
    events: u64,
    /// May change while an alert is up; its stage follows at once.
    pub patience: Patience,
    /// Since when stage times stand still.
    frozen: Option<Instant>,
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
        if e.kind == Kind::Opened {
            return;
        }
        // Never creates a session: an end says nothing about one we do not know.
        if let Kind::AgentStopped { id } = &e.kind {
            if let Some(session) = self.sessions.get_mut(&e.session) {
                session.helpers.remove(id);
            }
            return;
        }
        let known = self.sessions.contains_key(&e.session);
        // Nothing to answer, so nothing to know the session for.
        if !known && matches!(e.kind, Kind::Approval { pending: false, .. }) {
            return;
        }
        let begins = self.begins_turn(&e);
        self.events += 1;
        let alert = self.events;
        let session = self.sessions.entry(e.session).or_insert_with(|| Session {
            agent: e.agent,
            project: String::new(),
            phase: Phase::Idle,
            since: now,
            linger: Linger::NotYet,
            from: now,
            alert,
            wait: 0,
            waited: now,
            started: None,
            seen: false,
            helpers: HashMap::new(),
            approval: (false, 0),
            answered: None,
            idle: None,
            background: false,
        });
        // Not every event names its folder.
        if !e.project.is_empty() {
            session.project = e.project;
        }
        if !matches!(e.kind, Kind::Approval { .. }) {
            session.hooked(now);
            session.background = e.kind == Kind::Done { background: true };
        }
        match e.kind {
            Kind::TurnStarted if begins => {
                session.started = Some(now);
                session.enter(Phase::Working, now, alert);
            }
            Kind::TurnStarted => session.work(now, alert),
            // agy says so before every step of a turn. It only shows that the turn goes on.
            Kind::Working if e.agent == Agent::Agy && matches!(session.phase, Phase::Working) => {
                session.since = now;
            }
            Kind::Working => session.work(now, alert),
            Kind::Approval { pending, idle, at } => {
                if at > session.approval.1 {
                    session.idle = (idle && !pending).then(|| session.idle.unwrap_or(now));
                }
                session.approval(pending, at, known, now, alert);
            }
            Kind::Waiting { tool, input } => {
                // agy shows one prompt at a time: the question takes the place of the approval.
                if session.awaits_approval() {
                    session.phase = Phase::Working;
                }
                if let Phase::Waiting(pending) = &mut session.phase {
                    let known = pending.iter().any(|(t, i)| *t == tool && *i == input);
                    // A question arrives twice (PreToolUse, PermissionRequest): same alert.
                    // Any other tool that asks again shows a new prompt.
                    let new_prompt = !known || tool != QUESTION_TOOL;
                    if !known {
                        pending.push((tool, input));
                    }
                    if new_prompt && session.seen {
                        session.alert_anew(now, alert);
                    }
                } else {
                    session.enter(Phase::Waiting(vec![(tool, input)]), now, alert);
                    (session.wait, session.waited) = (alert, now);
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
                            session.work(now, alert);
                        } else if index == 0 {
                            // Prompts show one at a time: the next one takes the place of the
                            // oldest now, and nobody has seen or been told about it.
                            session.alert_anew(now, alert);
                        }
                    }
                }
                // First event of a session that was already running when we started.
                Phase::Idle if !known => session.work(now, alert),
                _ => {}
            },
            Kind::Done { background: true } => {
                // A background agent may still be waiting for an answer.
                if !matches!(session.phase, Phase::Waiting(_)) {
                    session.work(now, alert);
                }
            }
            Kind::Done { background: false } => {
                session.helpers.clear();
                if !matches!(session.phase, Phase::Done { .. } | Phase::Failed) {
                    let took = session.started.take().map(|start| now.duration_since(start));
                    session.enter(Phase::Done { took }, now, alert);
                }
            }
            Kind::Failed => {
                session.helpers.clear();
                if !matches!(session.phase, Phase::Failed) {
                    session.started = None;
                    session.enter(Phase::Failed, now, alert);
                }
            }
            Kind::Interrupted => {
                session.helpers.clear();
                session.started = None;
                session.enter(Phase::Idle, now, alert);
            }
            Kind::AgentStarted { id } => {
                session.helpers.entry(id).or_insert(now);
                if !known {
                    session.work(now, alert);
                }
            }
            Kind::Closed | Kind::Opened | Kind::AgentStopped { .. } => {}
        }
    }

    /// The user has looked at this session: stop nudging for its current alert.
    pub fn seen(&mut self, session: &str) {
        if let Some(session) = self.sessions.get_mut(session) {
            session.seen = true;
        }
    }

    /// Whether an alert lingers or may still begin to.
    pub fn may_linger(&self) -> bool {
        let open = |s: &Session| matches!(s.linger, Linger::NotYet | Linger::On);
        self.sessions.values().any(|s| s.alerting() && !s.minor() && open(s))
    }

    /// Keeps alerts at their bubble while the user is not absorbed. Call it often: when the reason is
    /// gone the stages start, and that alert does not linger again.
    ///
    /// `idle`: how long ago the last input was, only if it is known that no video plays.
    /// `in_view`: whether the window of the session is known to be in view.
    pub fn linger(&mut self, now: Instant, idle: Option<Duration>, in_view: impl Fn(&str) -> bool) {
        if self.frozen.is_some() {
            return;
        }
        let speed = self.speed();
        let within = |time: Duration, limit: f64| time < Duration::from_secs_f64(limit / speed);
        let busy = idle.is_some_and(|idle| within(idle, RECENT));
        for (id, s) in self.sessions.iter_mut().filter(|(_, s)| s.alerting()) {
            if s.minor() || matches!(s.linger, Linger::Over | Linger::Missed) {
                continue;
            }
            let age = now.saturating_duration_since(s.since);
            let on = busy && within(age, LINGER_BUSY) || within(age, LINGER_IN_VIEW) && in_view(id);
            if s.linger == Linger::On {
                if !on {
                    (s.linger, s.from) = (Linger::Over, now);
                }
            } else if stage_at(age, speed) != Stage::Bubble {
                // It has left the bubble and does not go back.
                s.linger = Linger::Missed;
            } else if on {
                s.linger = Linger::On;
            }
        }
    }

    /// Divides every time that patience stretches.
    fn speed(&self) -> f64 {
        speed() / self.patience.factor()
    }

    /// Every unseen alert starts over as a new one, the oldest first as before. One that has
    /// lingered does not do so again.
    pub fn restart_alerts(&mut self, now: Instant) {
        let mut due: Vec<_> = self.sessions.values_mut().filter(|s| s.alerting()).collect();
        due.sort_by_key(|s| (s.since, s.alert));
        for session in due {
            self.events += 1;
            let lingered = matches!(session.linger, Linger::On | Linger::Over);
            session.alert_anew(now, self.events);
            if lingered {
                session.linger = Linger::Over;
            }
        }
    }

    /// Stops the stage times, or lets them go on: every alert then has the age it had, and one
    /// raised in between starts at age 0. Told twice, the first time counts.
    pub fn freeze(&mut self, on: bool, now: Instant) {
        if on {
            self.frozen.get_or_insert(now);
        } else if let Some(from) = self.frozen.take() {
            for session in self.sessions.values_mut() {
                session.since += now.saturating_duration_since(session.since.max(from));
                session.from += now.saturating_duration_since(session.from.max(from));
            }
        }
    }

    pub fn remove(&mut self, session: &str) {
        self.sessions.remove(session);
    }

    pub fn knows(&self, session: &str) -> bool {
        self.sessions.contains_key(session)
    }

    /// Whether the user has just sent a prompt. Ask before the event is applied.
    pub fn begins_turn(&self, e: &Event) -> bool {
        let open = |s: &&Session| matches!(s.phase, Phase::Working | Phase::Waiting(_));
        let turn = self.sessions.get(&e.session).filter(open);
        match e.kind {
            // agy says so before every step.
            Kind::Working => e.agent == Agent::Claude || turn.is_none(),
            // The turn before may have ended without a word.
            Kind::TurnStarted => turn.is_none_or(|s| !s.background),
            _ => false,
        }
    }

    /// Acts on what agy's status line has kept saying for long enough. Call it often.
    pub fn settle(&mut self, now: Instant) {
        for s in self.sessions.values_mut() {
            let idle = s.idle.is_some_and(|since| now.saturating_duration_since(since) >= IDLE);
            match s.phase {
                // Not the approval that was answered, or we would have heard of its end.
                Phase::Working if s.approval.0 && !s.just_answered(now) => {
                    self.events += 1;
                    s.await_approval(now, self.events);
                }
                // The turn that asked has ended without a word.
                Phase::Waiting(_) if idle => {
                    self.events += 1;
                    s.started = None;
                    s.enter(Phase::Idle, now, self.events);
                }
                _ => {}
            }
        }
    }

    /// Forgets the turns of agy whose end nobody reported.
    pub fn drop_silent(&mut self, now: Instant) {
        self.sessions.retain(|_, s| {
            let working = s.agent == Agent::Agy && matches!(s.phase, Phase::Working);
            !working || now.saturating_duration_since(s.since) < SILENCE
        });
    }

    /// The number of the session's wait for an answer, the same through all its prompts. `None` once
    /// an event has ended it, or the session.
    pub fn wait(&self, session: &str) -> Option<u64> {
        let session = self.sessions.get(session)?;
        matches!(session.phase, Phase::Waiting(_)).then_some(session.wait)
    }

    /// Whether the session has an alert the user has not seen.
    pub fn alerting(&self, session: &str) -> bool {
        self.sessions.get(session).is_some_and(Session::alerting)
    }

    /// Whether no session has an alert that is unseen, or about to be raised by `settle`.
    pub fn quiet(&self) -> bool {
        let coming = |s: &Session| s.approval.0 && matches!(s.phase, Phase::Working);
        !self.sessions.values().any(|s| s.alerting() || coming(s))
    }

    /// Running subagents over all sessions.
    pub fn helpers(&self, now: Instant) -> u32 {
        let all = self.sessions.values().flat_map(|s| s.helpers.values());
        all.filter(|since| now.saturating_duration_since(**since) <= HELPER_LIFE).count() as u32
    }

    /// For a session that is still told about although its process is gone.
    pub fn end_helpers(&mut self, session: &str) {
        if let Some(session) = self.sessions.get_mut(session) {
            session.helpers.clear();
        }
    }

    /// Whether the turn is over and the user does not know: worth telling without the process.
    pub fn untold(&self, session: &str) -> bool {
        self.sessions
            .get(session)
            .is_some_and(|s| s.alerting() && !matches!(s.phase, Phase::Waiting(_)))
    }

    /// Every session: those waiting for an answer first, then the ends nobody has seen, then those
    /// at work, then the rest; the oldest first in each.
    pub fn list(&self, now: Instant) -> Vec<Listed> {
        let mut rows: Vec<_> = self
            .sessions
            .iter()
            .map(|(id, s)| {
                let (rank, status, from) = match &s.phase {
                    Phase::Waiting(pending) => {
                        let question = pending.first().is_some_and(|(tool, _)| tool == QUESTION_TOOL);
                        (0, if question { Status::Question } else { Status::Approval }, s.waited)
                    }
                    Phase::Done { .. } => (if s.seen { 3 } else { 1 }, Status::Done, s.since),
                    Phase::Failed => (if s.seen { 3 } else { 1 }, Status::Failed, s.since),
                    Phase::Working => (2, Status::Working, s.started.unwrap_or(s.since)),
                    Phase::Idle => (3, Status::Idle, s.since),
                };
                let seconds = (rank == 0 || status == Status::Working)
                    .then(|| now.saturating_duration_since(from).as_secs());
                let row = Listed { session: id.clone(), project: s.project.clone(), status, seconds };
                ((rank, from, s.alert), row)
            })
            .collect();
        rows.sort_by(|(a, x), (b, y)| a.cmp(b).then_with(|| x.session.cmp(&y.session)));
        rows.into_iter().map(|(_, row)| row).collect()
    }

    pub fn view(&self, now: Instant) -> View {
        self.view_holding(now, |_, _| false)
    }

    /// Like `view`, but an alert for which `hold(session, since)` is true looks like work.
    pub fn view_holding(&self, now: Instant, hold: impl Fn(&str, Instant) -> bool) -> View {
        // Lowest rank wins, then the one furthest in its stages, then the lower alert number so ties
        // are stable. An alert that stays at its bubble, for now or for good, comes after every one
        // that moves on: it must not keep that from its stages. Calm work is Claude's first, so the
        // mascot does not change with every step.
        let best = self
            .sessions
            .iter()
            .filter_map(|(id, s)| {
                let held = s.alerting() && hold(id, s.since);
                let stays = s.lingering() || s.minor();
                let rank = match (&s.phase, s.seen) {
                    _ if held => 5,
                    (Phase::Waiting(_), false) if !stays => 0,
                    (Phase::Done { .. } | Phase::Failed, false) if !stays => 1,
                    (Phase::Waiting(_), false) => 2,
                    (Phase::Done { .. } | Phase::Failed, false) => 3,
                    (Phase::Waiting(_), true) => 4,
                    (Phase::Working, _) => 5,
                    _ => return None,
                };
                let second = rank == 5 && s.agent != Agent::Claude;
                Some(((rank, second, s.from, s.alert), id, s, held))
            })
            .min_by_key(|(key, ..)| *key);
        let Some((_, id, s, held)) = best else {
            return View {
                agent: Agent::Claude,
                mood: Mood::Sleep,
                stage: Stage::Calm,
                text: String::new(),
                question: false,
                session: None,
                alert: 0,
            };
        };
        let age_at = self.frozen.map_or(now, |from| from.min(now));
        let age = age_at.saturating_duration_since(s.from);
        let nudge = if s.lingering() { Stage::Bubble } else { stage_at(age, self.speed()) };
        let project = &s.project;
        let mut question = false;
        let (mood, mut stage, mut text) = match &s.phase {
            _ if held => (Mood::Work, Stage::Calm, String::new()),
            Phase::Waiting(pending) => {
                // Only the tool's name, never its input.
                let tool = pending.first().map_or("", |(tool, _)| tool.as_str());
                question = tool == QUESTION_TOOL;
                let what = if question {
                    "sana soru sordu".to_owned()
                } else {
                    match tool_label(tool) {
                        name if name.is_empty() => "onay bekliyor".to_owned(),
                        name => format!("{name} onayı bekliyor"),
                    }
                };
                (Mood::Wait, nudge, format!("{project}: {what}"))
            }
            Phase::Done { took } => {
                let minutes = took.map_or(0, |took| took.as_secs() / 60);
                let text = if minutes > 0 {
                    format!("{project} bitti, {minutes} dk")
                } else {
                    format!("{project} bitti")
                };
                let stage = if s.minor() { Stage::Bubble } else { nudge };
                (Mood::Done, stage, text)
            }
            Phase::Failed => (Mood::Failed, nudge, format!("{project} hata verdi")),
            Phase::Working | Phase::Idle => (Mood::Work, Stage::Calm, String::new()),
        };
        if s.seen {
            stage = Stage::Calm;
            text.clear();
            question = false;
        }
        if !text.is_empty() {
            let others = self
                .sessions
                .iter()
                .filter(|(other, o)| *other != id && o.alerting() && !hold(other, o.since))
                .count();
            if others > 0 {
                text.push_str(&format!(" (+{others})"));
            }
        }
        let alert = if stage == Stage::Calm { 0 } else { s.alert };
        View { agent: s.agent, mood, stage, text, question, session: Some(id.clone()), alert }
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
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }
    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }
    fn check(state: &State, now: Instant, mood: Mood, stage: Stage) {
        let view = state.view(now);
        assert_eq!((view.mood, view.stage), (mood, stage));
    }
    /// Just before and at each boundary of an alert raised at `t`.
    fn check_every_stage(state: &State, t: Instant, mood: Mood) {
        let stages = [
            (0, Stage::Bubble),
            (10, Stage::Center),
            (15, Stage::Impatient),
            (20, Stage::Flushed),
            (30, Stage::Pause),
            (40, Stage::Sulk),
        ];
        for pair in stages.windows(2) {
            let ((from, stage), (to, _)) = (pair[0], pair[1]);
            check(state, t + secs(from), mood, stage);
            check(state, t + secs(to) - Duration::from_millis(1), mood, stage);
        }
        check(state, t + secs(40), mood, Stage::Sulk);
        check(state, t + secs(3600), mood, Stage::Sulk);
    }
    /// The user typed just now, and no video plays.
    const BUSY: Option<Duration> = Some(Duration::ZERO);
    fn replay(state: &mut State, now: Instant, body: &[u8]) {
        state.apply(parse_claude(body).expect("fixture must parse"), now);
    }

    #[test]
    fn waiting_stages() {
        let t = Instant::now();
        let mut s = State::new();
        check(&s, t, Mood::Sleep, Stage::Calm);
        s.apply(event("a", waiting("Bash", json!({}))), t);
        check_every_stage(&s, t, Mood::Wait);
        let view = s.view(t);
        assert_eq!(view.text, "sbypass: Bash onayı bekliyor");
        assert_eq!(view.session.as_deref(), Some("a"));
    }

    #[test]
    fn speed_divides_every_stage() {
        for (after, stage) in STAGES {
            let at = Duration::from_secs_f64(after / 2.0);
            assert_eq!(stage_at(at, 2.0), stage);
            assert_ne!(stage_at(at - Duration::from_millis(1), 2.0), stage);
        }
    }

    #[test]
    fn patience_multiplies_every_stage() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!({}))), t);
        for (patience, factor) in [(Patience::Calm, 2.0), (Patience::Normal, 1.0), (Patience::Hasty, 0.5)] {
            s.patience = patience;
            for (after, stage) in STAGES {
                let at = t + Duration::from_secs_f64(after * factor);
                assert_eq!(s.view(at).stage, stage, "{patience:?}");
                assert_ne!(s.view(at - Duration::from_millis(1)).stage, stage, "{patience:?}");
            }
        }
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
        check_every_stage(&s, t + secs(240), Mood::Done);
        assert_eq!(s.view(t + secs(840)).text, "sbypass bitti, 4 dk");

        let mut short = State::new();
        short.apply(event("b", Kind::Working), t);
        short.apply(event("b", done()), t + secs(59));
        assert_eq!(short.view(t + secs(59)).text, "sbypass bitti");
    }

    #[test]
    fn short_job_stays_a_bubble() {
        let t = Instant::now();
        let finished = |took: Duration| {
            let mut s = State::new();
            s.apply(event("a", Kind::Working), t);
            s.apply(event("a", done()), t + took);
            s
        };
        let mut short = finished(Duration::from_millis(29_999));
        for patience in [Patience::Calm, Patience::Normal, Patience::Hasty] {
            short.patience = patience;
            check(&short, t + secs(3600), Mood::Done, Stage::Bubble);
        }
        check_every_stage(&finished(secs(30)), t + secs(30), Mood::Done);
    }

    #[test]
    fn speed_divides_the_short_job_limit() {
        assert!(is_short(Some(Duration::from_millis(14_999)), 2.0));
        assert!(!is_short(Some(secs(15)), 2.0));
        assert!(!is_short(None, 1.0));
    }

    #[test]
    fn restarted_alerts_are_new_and_keep_their_order() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("z", waiting("Bash", json!(1))), t);
        s.apply(event("a", waiting("Bash", json!(1))), t + secs(1));
        s.apply(event("seen", done()), t);
        s.seen("seen");
        let old = s.view(t + secs(100));
        s.restart_alerts(t + secs(100));
        let new = s.view(t + secs(100));
        assert_eq!((new.session.as_deref(), new.stage), (Some("z"), Stage::Bubble));
        assert_ne!(new.alert, old.alert);
        assert_eq!(new.text, "sbypass: Bash onayı bekliyor (+1)");
    }

    fn agy(session: &str, kind: Kind) -> Event {
        Event { agent: Agent::Agy, ..event(session, kind) }
    }
    fn question() -> Kind {
        waiting("AskUserQuestion", Value::Null)
    }
    /// What agy's status line says at `at`.
    fn line(pending: bool, at: u64) -> Event {
        agy("a", Kind::Approval { pending, idle: false, at })
    }
    fn idle_line(at: u64) -> Event {
        agy("a", Kind::Approval { pending: false, idle: true, at })
    }
    /// A state with a turn of agy that started at `t`.
    fn agy_working(t: Instant) -> State {
        let mut s = State::new();
        s.apply(agy("a", Kind::Working), t);
        s
    }

    #[test]
    fn agy_question_is_answered_by_its_own_event_or_the_next_step() {
        let t = Instant::now();
        for answer in [tool_done("AskUserQuestion", Value::Null), Kind::Working] {
            let mut s = agy_working(t);
            s.apply(agy("a", question()), t + secs(1));
            let view = s.view(t + secs(1));
            assert_eq!((view.text.as_str(), view.question, view.agent), ("sbypass: sana soru sordu", true, Agent::Agy));
            s.apply(agy("a", answer), t + secs(5));
            check(&s, t + secs(500), Mood::Work, Stage::Calm);
            // The next one is a new alert.
            s.apply(agy("a", question()), t + secs(600));
            check(&s, t + secs(600), Mood::Wait, Stage::Bubble);
        }
    }

    #[test]
    fn steps_of_a_turn_keep_its_start() {
        let t = Instant::now();
        let mut s = agy_working(t);
        for step in 1..5 {
            s.apply(agy("a", Kind::Working), t + secs(step * 40));
        }
        s.apply(agy("a", done()), t + secs(180));
        assert_eq!(s.view(t + secs(180)).text, "sbypass bitti, 3 dk");
    }

    #[test]
    fn approval_is_raised_once_and_answered_once() {
        let t = Instant::now();
        let mut s = agy_working(t);
        s.apply(line(false, 1), t);
        check(&s, t, Mood::Work, Stage::Calm);
        s.apply(line(true, 2), t + secs(1));
        let first = s.view(t + secs(1));
        assert_eq!((first.text.as_str(), first.question), ("sbypass: onay bekliyor", false));
        // Said again: the same alert goes on, and one that was seen stays seen.
        s.apply(line(true, 3), t + secs(5));
        let same = s.view(t + secs(11));
        assert_eq!((same.alert, same.stage), (first.alert, Stage::Center));
        s.seen("a");
        s.apply(line(true, 4), t + secs(20));
        check(&s, t + secs(20), Mood::Wait, Stage::Calm);
        s.apply(line(false, 5), t + secs(21));
        check(&s, t + secs(21), Mood::Work, Stage::Calm);
        s.apply(line(true, 6), t + secs(22));
        check(&s, t + secs(22), Mood::Wait, Stage::Bubble);
        assert_ne!(s.view(t + secs(22)).alert, first.alert);
    }

    #[test]
    fn a_step_answers_an_approval_and_a_late_word_does_not_bring_it_back() {
        let t = Instant::now();
        let mut s = agy_working(t);
        s.apply(line(true, 1), t);
        s.apply(agy("a", Kind::Working), t + secs(3));
        check(&s, t + secs(3), Mood::Work, Stage::Calm);
        s.apply(line(true, 2), t + secs(3));
        check(&s, t + secs(3), Mood::Work, Stage::Calm);
        s.apply(line(false, 3), t + secs(3));
        s.apply(line(true, 4), t + secs(4));
        check(&s, t + secs(4), Mood::Wait, Stage::Bubble);
    }

    #[test]
    fn the_status_line_leaves_a_question_alone() {
        let t = Instant::now();
        let mut s = agy_working(t);
        s.apply(agy("a", question()), t);
        let alert = s.view(t).alert;
        s.apply(line(true, 1), t + secs(1));
        s.apply(line(false, 2), t + secs(2));
        s.apply(line(true, 3), t + secs(3));
        let view = s.view(t + secs(3));
        assert_eq!((view.alert, view.question), (alert, true));
        s.apply(agy("a", tool_done("AskUserQuestion", Value::Null)), t + secs(4));
        // Still what it said during the question.
        s.apply(line(true, 4), t + secs(4));
        check(&s, t + secs(4), Mood::Work, Stage::Calm);
    }

    #[test]
    fn a_question_takes_the_place_of_an_approval() {
        let t = Instant::now();
        let mut s = agy_working(t);
        s.apply(line(true, 1), t);
        s.seen("a");
        s.apply(agy("a", question()), t + secs(1));
        assert_eq!(s.view(t + secs(1)).text, "sbypass: sana soru sordu");
        s.apply(line(false, 2), t + secs(2));
        assert!(s.view(t + secs(2)).question);
        s.apply(agy("a", tool_done("AskUserQuestion", Value::Null)), t + secs(3));
        check(&s, t + secs(3), Mood::Work, Stage::Calm);
    }

    #[test]
    fn an_approval_right_after_the_end_is_a_late_word() {
        let t = Instant::now();
        for end in [done(), Kind::Failed, Kind::Interrupted] {
            let mut s = agy_working(t);
            s.apply(agy("a", end), t + secs(60));
            let before = s.view(t + secs(61));
            s.apply(line(true, 1), t + secs(61));
            s.apply(line(true, 2), t + secs(65));
            assert_eq!(s.view(t + secs(61)), before);
            // The next turn is told as usual.
            s.apply(line(false, 3), t + secs(66));
            s.apply(agy("a", Kind::Working), t + secs(70));
            s.apply(line(true, 4), t + secs(71));
            check(&s, t + secs(71), Mood::Wait, Stage::Bubble);
        }
    }

    #[test]
    fn status_lines_that_overtook_each_other_count_in_order() {
        let t = Instant::now();
        let mut s = agy_working(t);
        s.apply(line(true, 20), t);
        s.apply(line(false, 10), t);
        check(&s, t, Mood::Wait, Stage::Bubble);
        s.apply(line(false, 30), t);
        s.apply(line(true, 25), t);
        check(&s, t, Mood::Work, Stage::Calm);
    }

    #[test]
    fn every_approval_is_a_wait_of_its_own() {
        let t = Instant::now();
        let mut s = agy_working(t);
        s.apply(agy("a", question()), t);
        let mut waits = vec![s.wait("a").unwrap()];
        s.apply(agy("a", tool_done("AskUserQuestion", Value::Null)), t + secs(1));
        for at in [3, 5] {
            s.apply(line(false, at - 1), t + secs(at));
            s.apply(line(true, at), t + secs(at));
            waits.push(s.wait("a").unwrap());
        }
        assert!(waits.is_sorted_by(|a, b| a < b), "{waits:?}");
    }

    #[test]
    fn an_approval_is_raised_although_the_end_of_the_last_one_was_not_heard_of() {
        let t = Instant::now();
        let answers = [Kind::Working, Kind::TurnStarted, tool_done("AskUserQuestion", Value::Null)];
        // The word about the end comes too late, or never.
        for (answer, late) in answers.iter().flat_map(|a| [(a, true), (a, false)]) {
            let mut s = agy_working(t);
            s.apply(line(true, 10), t);
            if matches!(answer, Kind::ToolDone { .. }) {
                s.apply(agy("a", question()), t);
            }
            s.apply(agy("a", answer.clone()), t + secs(1));
            s.apply(line(true, 25), t + ms(1500));
            if late {
                s.apply(line(false, 20), t + ms(1500));
            }
            s.settle(t + ms(2900));
            check(&s, t + ms(2900), Mood::Work, Stage::Calm);
            s.settle(t + secs(3));
            check(&s, t + secs(3), Mood::Wait, Stage::Bubble);
            // Once only, and it is answered as usual.
            let alert = s.view(t + secs(3)).alert;
            s.settle(t + secs(4));
            s.apply(line(true, 30), t + secs(4));
            assert_eq!(s.view(t + secs(4)).alert, alert);
            s.apply(line(false, 40), t + secs(5));
            s.settle(t + secs(50));
            check(&s, t + secs(50), Mood::Work, Stage::Calm);
        }
    }

    #[test]
    fn a_late_word_is_not_raised_later() {
        let t = Instant::now();
        // It is taken back, or the turn has gone on or ended since.
        let ends = [line(false, 3), agy("a", Kind::Working), agy("a", Kind::Interrupted)];
        for end in ends {
            let mut s = agy_working(t);
            s.apply(line(true, 1), t);
            s.apply(agy("a", Kind::Working), t + secs(1));
            s.apply(line(true, 2), t + secs(1));
            s.apply(end, t + secs(2));
            for at in 2..20 {
                s.settle(t + secs(at));
                assert_eq!(s.view(t + secs(at)).stage, Stage::Calm);
            }
        }
    }

    #[test]
    fn an_approval_of_the_next_turn_is_raised_whatever_was_heard_of_the_last() {
        let t = Instant::now();
        for end in [done(), Kind::Failed, Kind::Interrupted] {
            let mut s = agy_working(t);
            s.apply(line(true, 1), t);
            s.apply(agy("a", end), t + secs(1));
            s.apply(line(true, 2), t + secs(1));
            s.apply(agy("a", Kind::TurnStarted), t + secs(60));
            s.apply(line(true, 9), t + secs(70));
            check(&s, t + secs(70), Mood::Wait, Stage::Bubble);
        }
    }

    #[test]
    fn a_question_ends_once_agy_has_been_idle_for_long() {
        let t = Instant::now();
        let mut s = agy_working(t);
        // From before the question, so it says nothing about it.
        s.apply(idle_line(1), t);
        s.apply(agy("a", question()), t);
        s.settle(t + secs(100_000));
        assert!(s.wait("a").is_some());
        s.apply(idle_line(2), t + secs(10));
        s.apply(line(false, 3), t + secs(20));
        s.settle(t + secs(400));
        assert!(s.wait("a").is_some());
        // Said again it counts from the first time, and one that was overtaken does not count.
        s.apply(idle_line(5), t + secs(500));
        s.apply(line(false, 4), t + secs(600));
        s.apply(idle_line(6), t + secs(700));
        s.settle(t + secs(799));
        assert!(s.wait("a").is_some());
        s.settle(t + secs(800));
        assert_eq!(s.wait("a"), None);
        check(&s, t + secs(800), Mood::Sleep, Stage::Calm);
        // The next turn is a new one.
        s.apply(agy("a", Kind::Working), t + secs(900));
        s.apply(agy("a", done()), t + secs(905));
        assert_eq!(s.view(t + secs(1000)).stage, Stage::Bubble);
    }

    #[test]
    fn a_turn_whose_end_was_not_reported_does_not_count_for_the_next() {
        let t = Instant::now();
        for asked in [false, true] {
            let mut s = agy_working(t);
            if asked {
                s.apply(agy("a", question()), t + secs(1));
            }
            s.apply(agy("a", Kind::TurnStarted), t + secs(120));
            s.apply(agy("a", Kind::Working), t + secs(122));
            s.apply(agy("a", done()), t + secs(125));
            // A short job never gets past its bubble.
            check(&s, t + secs(200), Mood::Done, Stage::Bubble);
        }
    }

    #[test]
    fn a_background_task_that_wakes_agy_up_keeps_the_start_of_the_turn() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(agy("a", Kind::TurnStarted), t);
        s.apply(agy("a", Kind::Done { background: true }), t + secs(5));
        s.apply(line(false, 1), t + secs(6));
        let woken = agy("a", Kind::TurnStarted);
        assert!(!s.begins_turn(&woken));
        s.apply(woken, t + secs(178));
        assert!(s.begins_turn(&agy("a", Kind::TurnStarted)));
        s.apply(agy("a", done()), t + secs(180));
        assert_eq!(s.view(t + secs(180)).text, "sbypass bitti, 3 dk");
    }

    #[test]
    fn only_an_open_approval_makes_a_session_known() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(line(false, 1), t);
        assert!(!s.knows("a"));
        s.apply(line(true, 2), t);
        check(&s, t, Mood::Wait, Stage::Bubble);
        s.apply(line(false, 3), t);
        check(&s, t, Mood::Work, Stage::Calm);
    }

    #[test]
    fn calm_work_of_claude_comes_before_that_of_agy() {
        let t = Instant::now();
        let mut s = agy_working(t);
        assert_eq!(s.view(t).agent, Agent::Agy);
        s.apply(event("c", Kind::Working), t + secs(1));
        for step in 1..5 {
            s.apply(agy("a", Kind::Working), t + secs(step));
            s.apply(event("c", Kind::Working), t + secs(step));
            assert_eq!(s.view(t + secs(step)).agent, Agent::Claude);
        }
        // Between alerts nothing changes: the oldest is shown.
        s.apply(agy("a", question()), t + secs(5));
        s.apply(event("c", waiting("Bash", json!(1))), t + secs(6));
        assert_eq!(s.view(t + secs(6)).agent, Agent::Agy);
        // An alert that is held back looks like work, and ranks like it.
        assert_eq!(s.view_holding(t + secs(6), |_, _| true).agent, Agent::Claude);
    }

    #[test]
    fn only_a_silent_turn_of_agy_is_forgotten() {
        let t = Instant::now();
        let mut s = agy_working(t);
        s.apply(event("claude", Kind::Working), t);
        s.apply(agy("asks", question()), t);
        s.apply(agy("done", done()), t);
        s.apply(agy("a", Kind::Working), t + secs(60));
        s.drop_silent(t + secs(30 * 60 + 59));
        assert!(s.knows("a"));
        s.drop_silent(t + secs(31 * 60));
        assert!(!s.knows("a"));
        for kept in ["claude", "asks", "done"] {
            assert!(s.knows(kept), "{kept}");
        }
    }

    #[test]
    fn failed_text() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", Kind::Failed), t);
        assert_eq!(s.view(t).text, "sbypass hata verdi");
        check_every_stage(&s, t, Mood::Failed);
        assert_eq!(serde_json::to_value(s.view(t)).unwrap()["mood"], "failed");
    }

    #[test]
    fn permission_names_the_tool() {
        let t = Instant::now();
        let text = |tool: &str| {
            let mut s = State::new();
            s.apply(event("a", waiting(tool, json!({"command": "secret"}))), t);
            s.view(t).text
        };
        assert_eq!(text("Write"), "sbypass: Write onayı bekliyor");
        assert_eq!(text("mcp__my_server__read_file"), "sbypass: read_file onayı bekliyor");
        assert_eq!(text("a__b"), "sbypass: a__b onayı bekliyor");
        assert_eq!(text(" Do\r\n\t \u{7} it "), "sbypass: Do it onayı bekliyor");
        let long = "ş".repeat(50);
        assert_eq!(text(&long), format!("sbypass: {} onayı bekliyor", "ş".repeat(40)));
        for empty in ["", " \n ", "mcp__server__"] {
            assert_eq!(text(empty), "sbypass: onay bekliyor");
        }
    }

    #[test]
    fn oldest_request_names_the_tool_and_the_sign() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s.apply(event("a", waiting("AskUserQuestion", json!(2))), t);
        assert_eq!((s.view(t).text.as_str(), s.view(t).question), ("sbypass: Bash onayı bekliyor", false));
        s.apply(event("a", tool_done("Bash", json!(1))), t);
        assert_eq!((s.view(t).text.as_str(), s.view(t).question), ("sbypass: sana soru sordu", true));
    }

    #[test]
    fn question_flag_only_for_a_shown_unseen_question() {
        let t = Instant::now();
        let mut s = State::new();
        assert!(!s.view(t).question);
        s.apply(event("a", waiting("AskUserQuestion", json!({}))), t);
        assert!(s.view(t).question);
        assert!(!s.view_holding(t, |_, _| true).question);
        s.seen("a");
        assert!(!s.view(t).question);
    }

    #[test]
    fn other_unseen_alerts_are_counted() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        assert_eq!(s.view(t).text, "sbypass: Bash onayı bekliyor");
        s.apply(event("b", done()), t + secs(1));
        s.apply(event("c", Kind::Failed), t + secs(2));
        s.apply(event("d", Kind::Working), t + secs(2));
        assert_eq!(s.view(t + secs(3)).text, "sbypass: Bash onayı bekliyor (+2)");
        // A held alert does not count, nor does a seen one.
        assert_eq!(s.view_holding(t + secs(3), |id, _| id == "c").text, "sbypass: Bash onayı bekliyor (+1)");
        s.seen("a");
        assert_eq!(s.view(t + secs(3)).text, "sbypass bitti (+1)");
        s.seen("b");
        assert_eq!(s.view(t + secs(3)).text, "sbypass hata verdi");
        s.seen("c");
        assert_eq!(s.view(t + secs(3)).text, "");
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
        check(&s, t + secs(20), Mood::Wait, Stage::Bubble);
        s.apply(event("a", tool_done("Write", json!(2))), t + secs(21));
        check(&s, t + secs(21), Mood::Work, Stage::Calm);
    }

    #[test]
    fn question_events_are_one_alert() {
        let t = Instant::now();
        let mut s = State::new();
        replay(&mut s, t, PRE_QUESTION);
        replay(&mut s, t + secs(5), PERMISSION_QUESTION);
        check(&s, t + secs(10), Mood::Wait, Stage::Center);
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
        check(&s, t + secs(130), Mood::Done, Stage::Center);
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
        check(&s, t + secs(110), Mood::Wait, Stage::Center);
    }

    #[test]
    fn next_prompt_alerts_after_the_seen_one_is_answered() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s.apply(event("a", waiting("Write", json!(2))), t);
        s.apply(event("a", waiting("Edit", json!(3))), t);
        s.seen("a");
        // The prompt on screen is still the seen one.
        s.apply(event("a", tool_done("Write", json!(2))), t + secs(5));
        check(&s, t + secs(90), Mood::Wait, Stage::Calm);
        s.apply(event("a", tool_done("Bash", json!(1))), t + secs(100));
        check(&s, t + secs(100), Mood::Wait, Stage::Bubble);
        check(&s, t + secs(110), Mood::Wait, Stage::Center);
        check(&s, t + secs(130), Mood::Wait, Stage::Pause);
    }

    #[test]
    fn next_prompt_has_its_own_alert_even_if_the_first_was_not_seen() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s.apply(event("a", waiting("Write", json!(2))), t + secs(5));
        check(&s, t + secs(70), Mood::Wait, Stage::Sulk);
        let first = s.view(t + secs(70)).alert;
        s.apply(event("a", tool_done("Bash", json!(1))), t + secs(70));
        check_every_stage(&s, t + secs(70), Mood::Wait);
        assert_ne!(s.view(t + secs(70)).alert, first);
    }

    #[test]
    fn first_prompt_keeps_its_alert_when_a_later_one_is_answered() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s.apply(event("a", waiting("Write", json!(2))), t + secs(5));
        let first = s.view(t + secs(5)).alert;
        s.apply(event("a", tool_done("Write", json!(2))), t + secs(9));
        check(&s, t + secs(9), Mood::Wait, Stage::Bubble);
        check(&s, t + secs(10), Mood::Wait, Stage::Center);
        check(&s, t + secs(30), Mood::Wait, Stage::Pause);
        assert_eq!(s.view(t + secs(30)).alert, first);
    }

    #[test]
    fn same_tool_asking_again_alerts_again() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s.seen("a");
        s.apply(event("a", waiting("Bash", json!(1))), t + secs(30));
        check(&s, t + secs(30), Mood::Wait, Stage::Bubble);
        s.apply(event("a", tool_done("Bash", json!(1))), t + secs(31));
        check(&s, t + secs(31), Mood::Work, Stage::Calm);
    }

    #[test]
    fn second_question_event_does_not_undo_seen() {
        let t = Instant::now();
        let mut s = State::new();
        replay(&mut s, t, PRE_QUESTION);
        s.seen(&s.view(t).session.unwrap());
        replay(&mut s, t, PERMISSION_QUESTION);
        check(&s, t + secs(60), Mood::Wait, Stage::Calm);
    }

    #[test]
    fn event_without_folder_keeps_the_project() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", Kind::Working), t);
        s.apply(Event { project: String::new(), ..event("a", waiting("Bash", json!(1))) }, t);
        assert_eq!(s.view(t).text, "sbypass: Bash onayı bekliyor");
    }

    #[test]
    fn alert_number_survives_another_session() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", done()), t);
        let first = s.view(t + secs(10));
        assert_eq!((first.session.as_deref(), first.stage), (Some("a"), Stage::Center));
        s.apply(event("b", waiting("Bash", json!(1))), t + secs(21));
        let other = s.view(t + secs(21));
        assert_eq!((other.session.as_deref(), other.stage), (Some("b"), Stage::Bubble));
        assert_ne!(other.alert, first.alert);
        s.apply(event("b", Kind::Closed), t + secs(22));
        assert_eq!(s.view(t + secs(22)).alert, first.alert);
        // A new alert of the same session, even after it was closed, has a new number.
        s.apply(event("a", Kind::Closed), t + secs(23));
        s.apply(event("a", done()), t + secs(23));
        assert_ne!(s.view(t + secs(23)).alert, first.alert);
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
        replay(&mut s, t + secs(40), STOP);
        replay(&mut s, t + Duration::from_millis(42_300), STOP);
        check(&s, t + secs(50), Mood::Done, Stage::Center);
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

    fn started(id: &str) -> Kind {
        Kind::AgentStarted { id: id.into() }
    }
    fn stopped(id: &str) -> Kind {
        Kind::AgentStopped { id: id.into() }
    }

    #[test]
    fn subagents_are_counted_by_id_over_all_sessions() {
        let t = Instant::now();
        let mut s = State::new();
        assert_eq!(s.helpers(t), 0);
        // A stop before its start, for an unknown and then for a known session.
        s.apply(event("a", stopped("1")), t);
        check(&s, t, Mood::Sleep, Stage::Calm);
        assert_eq!(s.view(t).session, None);
        replay(&mut s, t, SUBAGENT_START);
        replay(&mut s, t, SUBAGENT_START);
        assert_eq!(s.helpers(t), 1);
        s.apply(event("b", Kind::Working), t);
        s.apply(event("b", stopped("1")), t);
        s.apply(event("b", started("1")), t);
        s.apply(event("b", started("2")), t);
        assert_eq!(s.helpers(t), 3);
        replay(&mut s, t, SUBAGENT_STOP);
        replay(&mut s, t, SUBAGENT_STOP);
        assert_eq!(s.helpers(t), 2);
    }

    #[test]
    fn subagent_events_leave_a_known_session_alone() {
        let t = Instant::now();
        for kind in [Kind::Working, waiting("Bash", json!(1)), done(), Kind::Failed, Kind::Interrupted] {
            for seen in [false, true] {
                let mut s = State::new();
                s.apply(event("a", kind.clone()), t);
                if seen {
                    s.seen("a");
                }
                let before = s.view(t + secs(12));
                s.apply(event("a", started("1")), t + secs(11));
                assert_eq!(s.view(t + secs(12)), before, "{kind:?} {seen}");
                s.apply(event("a", stopped("1")), t + secs(11));
                assert_eq!(s.view(t + secs(12)), before, "{kind:?} {seen}");
            }
        }
    }

    #[test]
    fn a_start_makes_an_unknown_session_work() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", started("1")), t);
        check(&s, t, Mood::Work, Stage::Calm);
        assert_eq!(s.view(t).session.as_deref(), Some("a"));
    }

    #[test]
    fn subagents_end_with_the_turn_or_the_session() {
        let t = Instant::now();
        let after = |kind: Kind| {
            let mut s = State::new();
            s.apply(event("a", started("1")), t);
            s.apply(event("a", kind), t);
            s.helpers(t)
        };
        for kind in [done(), Kind::Failed, Kind::Interrupted, Kind::Closed] {
            assert_eq!(after(kind.clone()), 0, "{kind:?}");
        }
        let background = Kind::Done { background: true };
        for kind in [Kind::Working, waiting("Bash", json!(1)), tool_done("Bash", json!(1)), background] {
            assert_eq!(after(kind.clone()), 1, "{kind:?}");
        }
        // Also when the turn's end changes nothing else.
        for kind in [done(), Kind::Failed] {
            let mut s = State::new();
            s.apply(event("a", kind.clone()), t);
            s.apply(event("a", started("1")), t);
            s.apply(event("a", kind), t);
            assert_eq!(s.helpers(t), 0);
        }
        let mut s = State::new();
        s.apply(event("a", started("1")), t);
        s.remove("a");
        assert_eq!(s.helpers(t), 0);
    }

    #[test]
    fn a_subagent_older_than_two_hours_is_dropped() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", started("1")), t);
        s.apply(event("a", started("1")), t + secs(3600));
        s.apply(event("a", started("2")), t + secs(3600));
        assert_eq!(s.helpers(t + secs(7200)), 2);
        assert_eq!(s.helpers(t + secs(7201)), 1);
        assert_eq!(s.helpers(t + secs(10801)), 0);
    }

    #[test]
    fn frozen_stages_stand_still_and_go_on_where_they_were() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s.freeze(true, t + secs(12));
        s.freeze(true, t + secs(50)); // told twice
        check(&s, t + secs(500), Mood::Wait, Stage::Center);
        // Raised while frozen: age 0.
        s.apply(event("b", waiting("Bash", json!(1))), t + secs(100));
        s.freeze(false, t + secs(1000));
        check(&s, t + secs(1002), Mood::Wait, Stage::Center);
        check(&s, t + secs(1003), Mood::Wait, Stage::Impatient);
        s.seen("a");
        check(&s, t + secs(1009), Mood::Wait, Stage::Bubble);
        check(&s, t + secs(1010), Mood::Wait, Stage::Center);
    }

    #[test]
    fn a_wait_ends_with_its_answer_or_the_session() {
        let t = Instant::now();
        let after = |kind: Kind| {
            let mut s = State::new();
            s.apply(event("a", waiting("Bash", json!(1))), t);
            let wait = s.wait("a").unwrap();
            s.apply(event("a", kind), t);
            s.wait("a") == Some(wait)
        };
        // The answer itself, a denial, and what shows that the answer was missed.
        let bash = tool_done("Bash", json!(1));
        for kind in [bash.clone(), Kind::Interrupted, Kind::Working, done(), Kind::Failed, Kind::Closed] {
            assert!(!after(kind.clone()), "{kind:?}");
        }
        // Another tool, a further prompt, and subagents that come, go or still run.
        let others = [
            tool_done("Read", json!(1)),
            waiting("Write", json!(2)),
            waiting("Bash", json!(1)),
            Kind::Done { background: true },
            started("1"),
            stopped("1"),
        ];
        for kind in others {
            assert!(after(kind.clone()), "{kind:?}");
        }
        // The next prompt of the same wait, and then another wait.
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s.apply(event("a", waiting("Write", json!(2))), t);
        let wait = s.wait("a");
        s.seen("a");
        s.apply(event("a", bash), t);
        assert!(s.wait("a") == wait && s.alerting("a"));
        s.apply(event("a", tool_done("Write", json!(2))), t);
        assert_eq!(s.wait("a"), None);
        s.apply(event("a", waiting("Bash", json!(1))), t);
        assert!(s.wait("a").is_some() && s.wait("a") != wait);
        // A finished turn is an alert, but waits for nothing.
        s.apply(event("b", done()), t);
        assert!(s.alerting("b") && s.wait("b").is_none());
    }

    fn alerting(t: Instant) -> State {
        let mut s = State::new();
        s.apply(event("a", waiting("Bash", json!(1))), t);
        s
    }

    #[test]
    fn a_busy_user_keeps_the_bubble_for_two_minutes_at_most() {
        let t = Instant::now();
        let mut s = alerting(t);
        for second in 0..120 {
            s.linger(t + secs(second), BUSY, |_| false);
            check(&s, t + secs(second), Mood::Wait, Stage::Bubble);
        }
        let alert = s.view(t).alert;
        s.linger(t + secs(120), BUSY, |_| true);
        assert!(!s.may_linger());
        check_every_stage(&s, t + secs(120), Mood::Wait);
        // Still the same alert, and it does not linger again.
        assert_eq!(s.view(t + secs(120)).alert, alert);
        s.linger(t + secs(121), BUSY, |_| true);
        check(&s, t + secs(130), Mood::Wait, Stage::Center);
    }

    #[test]
    fn input_counts_for_ten_seconds() {
        let t = Instant::now();
        let mut s = alerting(t);
        s.linger(t + secs(5), Some(Duration::from_millis(9_999)), |_| false);
        check(&s, t + secs(60), Mood::Wait, Stage::Bubble);
        s.linger(t + secs(60), Some(secs(10)), |_| false);
        check_every_stage(&s, t + secs(60), Mood::Wait);
        // Typing again changes nothing.
        s.linger(t + secs(61), BUSY, |_| false);
        check(&s, t + secs(70), Mood::Wait, Stage::Center);
    }

    #[test]
    fn a_window_in_view_keeps_the_bubble_for_half_a_minute() {
        let t = Instant::now();
        let mut s = alerting(t);
        s.linger(t, None, |id| id == "a");
        s.linger(t + Duration::from_millis(29_999), None, |_| true);
        assert!(s.may_linger());
        s.linger(t + secs(30), None, |_| true);
        check_every_stage(&s, t + secs(30), Mood::Wait);
        // Covered before that, it ends at once.
        let mut s = alerting(t);
        s.linger(t, None, |_| true);
        s.linger(t + secs(12), None, |_| false);
        check_every_stage(&s, t + secs(12), Mood::Wait);
    }

    #[test]
    fn both_reasons_together_last_two_minutes_from_the_start() {
        let t = Instant::now();
        let mut s = alerting(t);
        s.linger(t, None, |_| true);
        for second in 1..120 {
            s.linger(t + secs(second), BUSY, |_| true);
        }
        check(&s, t + secs(119), Mood::Wait, Stage::Bubble);
        s.linger(t + secs(120), BUSY, |_| true);
        check_every_stage(&s, t + secs(120), Mood::Wait);
        // One that begins late is not longer for it.
        let mut s = alerting(t);
        s.linger(t + secs(9), BUSY, |_| false);
        s.linger(t + secs(120), BUSY, |_| false);
        check_every_stage(&s, t + secs(120), Mood::Wait);
    }

    #[test]
    fn without_a_reason_the_stages_are_as_ever() {
        let t = Instant::now();
        let mut s = alerting(t);
        for second in 0..10 {
            s.linger(t + secs(second), None, |_| false);
        }
        check_every_stage(&s, t, Mood::Wait);
        // Nor does an alert go back to its bubble.
        s.linger(t + secs(10), BUSY, |_| true);
        check_every_stage(&s, t, Mood::Wait);
        s.patience = Patience::Calm;
        s.linger(t + secs(11), BUSY, |_| true);
        check(&s, t + secs(20), Mood::Wait, Stage::Center);
    }

    #[test]
    fn patience_stretches_the_lingering() {
        let t = Instant::now();
        let ms = |seconds: f64| Duration::from_secs_f64(seconds);
        let bit = Duration::from_millis(1);
        for (patience, factor) in [(Patience::Calm, 2.0), (Patience::Hasty, 0.5)] {
            let state = || State { patience, ..alerting(t) };
            for (limit, busy) in [(120.0, true), (30.0, false)] {
                let mut s = state();
                let idle = busy.then_some(ms(10.0 * factor) - bit);
                s.linger(t, idle, |_| !busy);
                s.linger(t + ms(limit * factor) - bit, idle, |_| !busy);
                assert!(s.may_linger(), "{patience:?} {limit}");
                s.linger(t + ms(limit * factor), idle, |_| !busy);
                assert!(!s.may_linger(), "{patience:?} {limit}");
            }
            let mut s = state();
            s.linger(t, Some(ms(10.0 * factor)), |_| false);
            check(&s, t + ms(10.0 * factor), Mood::Wait, Stage::Center);
        }
    }

    #[test]
    fn a_short_job_lingering_or_not_stays_a_bubble() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", Kind::Working), t);
        s.apply(event("a", done()), t + secs(5));
        s.linger(t + secs(5), BUSY, |_| true);
        s.linger(t + secs(125), BUSY, |_| true);
        assert!(!s.may_linger());
        check(&s, t + secs(3600), Mood::Done, Stage::Bubble);
    }

    #[test]
    fn an_alert_that_stays_a_bubble_never_hides_one_that_moves_on() {
        let t = Instant::now();
        let shown = |s: &mut State, second: u64| {
            s.linger(t + secs(second), None, |id| id == "late" || id == "a");
            let view = s.view(t + secs(second));
            (view.session.unwrap(), view.stage)
        };
        // A short job, older by its stage times than what has lingered.
        let mut s = State::new();
        s.apply(event("late", Kind::Failed), t);
        s.apply(event("short", Kind::Working), t);
        s.apply(event("short", done()), t + secs(1));
        assert_eq!(shown(&mut s, 1).1, Stage::Bubble);
        assert_eq!(shown(&mut s, 30), ("late".into(), Stage::Bubble));
        assert_eq!(shown(&mut s, 40), ("late".into(), Stage::Center));
        // Nor does a lingering request hide what is far in its stages, until it moves on itself.
        let mut s = State::new();
        s.apply(event("b", Kind::Failed), t);
        assert_eq!(shown(&mut s, 15), ("b".into(), Stage::Impatient));
        s.apply(event("a", waiting("Bash", json!(1))), t + secs(16));
        assert_eq!(shown(&mut s, 16), ("b".into(), Stage::Impatient));
        assert_eq!(shown(&mut s, 45), ("b".into(), Stage::Sulk));
        assert_eq!(shown(&mut s, 46), ("a".into(), Stage::Bubble));
        assert_eq!(shown(&mut s, 56), ("a".into(), Stage::Center));
        // Among those that stay, a request still comes first.
        let mut s = State::new();
        s.apply(event("short", Kind::Working), t);
        s.apply(event("short", done()), t + secs(1));
        s.apply(event("a", waiting("Bash", json!(1))), t + secs(2));
        assert_eq!(shown(&mut s, 2), ("a".into(), Stage::Bubble));
    }

    #[test]
    fn nothing_is_asked_for_a_short_job() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", Kind::Working), t);
        s.apply(event("a", done()), t + secs(5));
        assert!(!s.may_linger());
        s.linger(t + secs(5), None, |_| panic!("asked"));
        s.apply(event("b", done()), t + secs(5));
        assert!(s.may_linger());
    }

    #[test]
    fn a_restarted_alert_that_had_no_reason_to_linger_may_do_so() {
        let t = Instant::now();
        let mut s = alerting(t);
        s.linger(t + secs(12), None, |_| false);
        assert!(!s.may_linger());
        s.restart_alerts(t + secs(50));
        s.linger(t + secs(50), BUSY, |_| false);
        check(&s, t + secs(100), Mood::Wait, Stage::Bubble);
        // Once only, also then.
        s.restart_alerts(t + secs(100));
        s.linger(t + secs(100), BUSY, |_| false);
        check(&s, t + secs(110), Mood::Wait, Stage::Center);
    }

    #[test]
    fn a_seen_alert_does_not_linger_and_the_next_one_may() {
        let t = Instant::now();
        let mut s = alerting(t);
        s.linger(t, BUSY, |_| false);
        s.seen("a");
        assert!(!s.may_linger());
        check(&s, t, Mood::Wait, Stage::Calm);
        s.linger(t + secs(200), BUSY, |_| false);
        s.apply(event("a", waiting("Bash", json!(2))), t + secs(200));
        s.linger(t + secs(200), BUSY, |_| false);
        check(&s, t + secs(300), Mood::Wait, Stage::Bubble);
    }

    #[test]
    fn a_restarted_alert_lingers_only_if_it_has_not() {
        let t = Instant::now();
        let mut s = alerting(t);
        s.linger(t, BUSY, |_| false);
        s.apply(event("b", waiting("Bash", json!(1))), t + secs(1));
        s.restart_alerts(t + secs(50));
        s.linger(t + secs(50), BUSY, |_| false);
        // "a" goes on at once, "b" lingers for the first time.
        let view = s.view(t + secs(60));
        assert_eq!((view.session.as_deref(), view.stage), (Some("a"), Stage::Center));
        s.seen("a");
        check(&s, t + secs(60), Mood::Wait, Stage::Bubble);
        assert!(s.may_linger());
    }

    #[test]
    fn frozen_lingering_goes_on_where_it_was() {
        let t = Instant::now();
        let mut s = alerting(t);
        s.linger(t, None, |_| true);
        s.freeze(true, t + secs(20));
        s.linger(t + secs(500), None, |_| false); // nothing is in view on a locked screen
        check(&s, t + secs(500), Mood::Wait, Stage::Bubble);
        s.freeze(false, t + secs(1000));
        s.linger(t + secs(1009), None, |_| true);
        check(&s, t + secs(1009), Mood::Wait, Stage::Bubble);
        s.linger(t + secs(1010), None, |_| true);
        // Frozen after it: the stages keep the age they had.
        s.freeze(true, t + secs(1022));
        s.freeze(false, t + secs(2000));
        check(&s, t + secs(2002), Mood::Wait, Stage::Center);
        check(&s, t + secs(2003), Mood::Wait, Stage::Impatient);
    }

    #[test]
    fn a_lingering_alert_does_not_hide_one_that_moves_on() {
        let t = Instant::now();
        let mut s = alerting(t);
        s.apply(event("b", waiting("Bash", json!(1))), t + secs(1));
        let shown = |s: &mut State, second: u64| {
            s.linger(t + secs(second), None, |id| id == "a");
            let view = s.view(t + secs(second));
            (view.session.unwrap(), view.stage)
        };
        assert_eq!(shown(&mut s, 1), ("b".into(), Stage::Bubble));
        assert_eq!(shown(&mut s, 11), ("b".into(), Stage::Center));
        // Once it is over it does not push in front either.
        assert_eq!(shown(&mut s, 31), ("b".into(), Stage::Pause));
        s.seen("b");
        assert_eq!(shown(&mut s, 40), ("a".into(), Stage::Bubble));
        assert_eq!(shown(&mut s, 41), ("a".into(), Stage::Center));
    }

    fn listed(state: &State, now: Instant) -> Vec<(String, Status, Option<u64>)> {
        state.list(now).into_iter().map(|row| (row.session, row.status, row.seconds)).collect()
    }

    #[test]
    fn the_list_puts_what_waits_first_then_the_unseen_the_working_and_the_rest() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("seen", done()), t);
        s.seen("seen");
        s.apply(event("idle", Kind::Interrupted), t + secs(1));
        s.apply(event("work", Kind::TurnStarted), t + secs(2));
        s.apply(event("failed", Kind::Failed), t + secs(3));
        s.apply(event("done", done()), t + secs(4));
        s.apply(event("question", waiting(QUESTION_TOOL, json!({}))), t + secs(5));
        s.apply(event("approval", waiting("Bash", json!({}))), t + secs(6));
        s.seen("approval"); // seen, but not answered
        let expected = [
            ("question", Status::Question, Some(95)),
            ("approval", Status::Approval, Some(94)),
            ("failed", Status::Failed, None),
            ("done", Status::Done, None),
            ("work", Status::Working, Some(98)),
            ("seen", Status::Done, None),
            ("idle", Status::Idle, None),
        ];
        let expected: Vec<_> = expected.map(|(id, status, seconds)| (id.to_owned(), status, seconds)).into();
        assert_eq!(listed(&s, t + secs(100)), expected);
        assert_eq!(s.list(t + secs(100))[0].project, "sbypass");
    }

    #[test]
    fn rows_of_the_same_age_keep_their_order() {
        let t = Instant::now();
        let mut s = State::new();
        for id in ["c", "a", "d", "b"] {
            s.apply(event(id, Kind::TurnStarted), t);
        }
        let order: Vec<_> = s.list(t).into_iter().map(|row| row.session).collect();
        assert_eq!(order, ["c", "a", "d", "b"]);
    }

    #[test]
    fn a_wait_is_counted_from_its_start_and_work_from_the_turn() {
        let t = Instant::now();
        let mut s = State::new();
        s.apply(event("a", Kind::TurnStarted), t);
        s.apply(event("a", waiting("Bash", json!(1))), t + secs(10));
        s.apply(event("a", waiting("Bash", json!(2))), t + secs(20));
        s.apply(event("a", tool_done("Bash", json!(1))), t + secs(30));
        // Another prompt of the same wait does not start it again.
        assert_eq!(s.list(t + secs(70))[0].seconds, Some(60));
        s.apply(event("a", tool_done("Bash", json!(2))), t + secs(70));
        assert_eq!(listed(&s, t + secs(90)), [("a".to_owned(), Status::Working, Some(90))]);
        // agy says before every step that it goes on.
        s.apply(agy("b", Kind::Working), t + secs(100));
        s.apply(agy("b", Kind::Working), t + secs(160));
        assert_eq!(s.list(t + secs(170))[1].seconds, Some(70));
    }

    #[test]
    fn statuses_are_told_in_lowercase() {
        let all = [Status::Approval, Status::Question, Status::Done, Status::Failed, Status::Working, Status::Idle];
        let told = serde_json::to_string(&all).unwrap();
        assert_eq!(told, r#"["approval","question","done","failed","working","idle"]"#);
    }
}
