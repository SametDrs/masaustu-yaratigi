//! The balloon that tells a new user that nothing is linked yet. Once per version of the app, only
//! over the calm creature.

use crate::agy;
use crate::install::Hooks;
use std::time::{Duration, Instant};

/// How long the balloon stays by itself.
const LENGTH: Duration = Duration::from_secs(60);
/// Up for less than this, nobody can have read it.
const SEEN: Duration = Duration::from_secs(2);
/// The most that counts between two ticks: a sleeping computer shows nothing.
const STEP: Duration = Duration::from_secs(1);

/// What is wrong with the link to Claude Code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lack {
    Missing,
    Partial,
}

impl Lack {
    fn text(self) -> &'static str {
        match self {
            Lack::Missing => "Seni henüz duyamıyorum. Bağlamak için bana tıkla",
            Lack::Partial => "Claude bağlantım eksik. Tamamlamak için bana tıkla",
        }
    }
}

/// What there is to tell. Who uses only Antigravity lacks nothing, and what cannot be read is no
/// reason to speak.
pub fn lack(claude: Result<Hooks, String>, agy: Result<agy::Status, String>) -> Option<Lack> {
    match (claude, agy) {
        (Err(_), _) | (_, Err(_)) | (_, Ok(agy::Status::Installed)) => None,
        (Ok(Hooks::Missing), _) => Some(Lack::Missing),
        (Ok(Hooks::Partial), _) => Some(Lack::Partial),
        (Ok(Hooks::Installed), _) => None,
    }
}

#[derive(Default)]
pub struct Meeting {
    lack: Option<Lack>,
    /// Nothing is told any more in this run.
    over: bool,
    /// An event arrived.
    heard: bool,
    /// How long it has been on screen, and when it was last seen there.
    up: Duration,
    last: Option<Instant>,
    /// It really was on screen, and whether that was reported.
    told: bool,
    reported: bool,
}

impl Meeting {
    pub fn offer(&mut self, lack: Lack) {
        let untrue = self.heard && lack == Lack::Missing;
        self.lack = Some(lack).filter(|_| !self.over && !untrue);
    }

    /// The link is there now, or something else took its place.
    pub fn end(&mut self) {
        self.over = true;
        self.lack = None;
        self.last = None;
    }

    /// An event arrived, so it is not true that nothing is heard.
    pub fn heard(&mut self) {
        self.heard = true;
        if self.lack == Some(Lack::Missing) {
            self.end();
        }
    }

    /// The balloon was clicked, so it was seen.
    pub fn clicked(&mut self) {
        self.told = true;
        self.end();
    }

    /// What to show now. `alert`: there is a real one, after which it does not come back. `clear`:
    /// the calm creature can be seen; until it can the balloon waits.
    pub fn tick(&mut self, alert: bool, clear: bool, now: Instant) -> Option<&'static str> {
        if let Some(last) = self.last.take() {
            self.up += now.saturating_duration_since(last).min(STEP);
            self.told |= self.up >= SEEN;
            if alert || self.up >= LENGTH {
                self.end();
            }
        } else if alert && !self.up.is_zero() {
            self.end();
        }
        let lack = self.lack.filter(|_| clear && !alert)?;
        self.last = Some(now);
        Some(lack.text())
    }

    /// Whether the balloon is on screen.
    pub fn up(&self) -> bool {
        self.last.is_some()
    }

    /// Whether to remember now that it was told. Only once.
    pub fn news(&mut self) -> bool {
        self.told && !std::mem::replace(&mut self.reported, self.told)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agy::Status;

    #[test]
    fn it_speaks_only_when_nothing_is_linked() {
        let others = [Status::Missing, Status::Partial, Status::Blocked, Status::Absent];
        for agy in others {
            assert_eq!(lack(Ok(Hooks::Missing), Ok(agy)), Some(Lack::Missing));
            assert_eq!(lack(Ok(Hooks::Partial), Ok(agy)), Some(Lack::Partial));
            assert_eq!(lack(Ok(Hooks::Installed), Ok(agy)), None);
        }
        for hooks in [Hooks::Missing, Hooks::Partial, Hooks::Installed] {
            assert_eq!(lack(Ok(hooks), Ok(Status::Installed)), None);
            assert_eq!(lack(Ok(hooks), Err("x".into())), None);
        }
        assert_eq!(lack(Err("x".into()), Ok(Status::Missing)), None);
    }

    /// Ticks every 250 ms, as the engine does, and returns how often the balloon was up.
    fn run(meeting: &mut Meeting, from: Instant, ticks: u32, alert: bool, clear: bool) -> u32 {
        let at = |i| from + Duration::from_millis(250) * i;
        (0..ticks).filter(|i| meeting.tick(alert, clear, at(*i)).is_some()).count() as u32
    }

    fn offered() -> Meeting {
        let mut meeting = Meeting::default();
        meeting.offer(Lack::Missing);
        meeting
    }

    #[test]
    fn it_goes_after_a_minute_and_is_told_once() {
        let (t, mut m) = (Instant::now(), offered());
        assert_eq!(run(&mut m, t, 8, false, true), 8);
        assert!(!m.news());
        let t = t + SEEN;
        assert_eq!(run(&mut m, t, 1, false, true), 1);
        assert!(m.news() && !m.news());
        assert_eq!(run(&mut m, t + STEP / 4, 1000, false, true), 4 * 58 - 1);
        assert!(!m.news());
        m.offer(Lack::Partial);
        assert_eq!(run(&mut m, t + LENGTH * 9, 4, false, true), 0);
    }

    #[test]
    fn time_out_of_sight_does_not_count() {
        let (t, mut m) = (Instant::now(), offered());
        assert_eq!(run(&mut m, t, 1000, false, false), 0);
        assert!(!m.news());
        let t = t + LENGTH * 9;
        assert_eq!(run(&mut m, t, 4, false, true), 4);
        // The computer slept.
        assert_eq!(run(&mut m, t + LENGTH * 9, 1, false, true), 1);
        assert!(!m.news());
    }

    #[test]
    fn an_alert_takes_its_place_for_good() {
        let (t, mut m) = (Instant::now(), offered());
        // One before it was ever up does not count.
        assert_eq!(run(&mut m, t, 4, true, false), 0);
        assert_eq!(run(&mut m, t + LENGTH, 2, false, true), 2);
        assert_eq!(run(&mut m, t + LENGTH * 2, 1, true, false), 0);
        assert_eq!(run(&mut m, t + LENGTH * 3, 4, false, true), 0);
        assert!(!m.news(), "too short to be read");
        // The same when it was hidden meanwhile.
        let mut m = offered();
        run(&mut m, t, 2, false, true);
        run(&mut m, t + STEP, 2, false, false);
        run(&mut m, t + STEP * 2, 1, true, false);
        assert_eq!(run(&mut m, t + STEP * 3, 4, false, true), 0);
    }

    #[test]
    fn a_link_ends_it_and_a_click_counts_as_told() {
        let t = Instant::now();
        // Also when the answer from before the link comes late.
        let mut m = Meeting::default();
        m.end();
        m.offer(Lack::Missing);
        assert_eq!(run(&mut m, t, 4, false, true), 0);
        let mut m = offered();
        run(&mut m, t, 1, false, true);
        m.clicked();
        assert_eq!(run(&mut m, t + STEP, 4, false, true), 0);
        assert!(m.news() && !m.news());
    }

    #[test]
    fn an_event_disproves_only_that_nothing_is_heard() {
        let t = Instant::now();
        for (lack, up) in [(Lack::Missing, 0), (Lack::Partial, 1)] {
            let mut m = Meeting::default();
            m.offer(lack);
            m.heard();
            assert_eq!(run(&mut m, t, 1, false, true), up);
            // Or while the files were still being read.
            let mut m = Meeting::default();
            m.heard();
            m.offer(lack);
            assert_eq!(run(&mut m, t, 1, false, true), up);
        }
    }

    #[test]
    fn nothing_counts_after_the_end() {
        let (t, mut m) = (Instant::now(), offered());
        run(&mut m, t, 8, false, true); // 250 ms short of being told
        m.end();
        run(&mut m, t + SEEN, 4, false, true);
        assert!(!m.news());
    }
}
