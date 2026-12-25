//! Pausing and resuming media. `WindowsPlayer` blocks on WinRT calls: never use it on the UI thread.

use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

/// How long `resume` waits for players that have not reported their pause yet.
const SETTLE: Duration = Duration::from_secs(1);
/// A pause that has not shown up by now was ignored: one that comes later is the user's.
const IGNORED: Duration = SETTLE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Playback {
    Playing,
    Paused,
    /// Between two states, so it may still turn out to be paused.
    Changing,
    /// Closed, stopped or not started.
    Other,
}

pub trait Player {
    type Session;
    /// The sessions that are playing right now.
    fn playing(&self) -> Vec<Self::Session>;
    fn playback(&self, session: &Self::Session) -> Playback;
    /// Whether the pause was accepted. The player may report it only later.
    fn pause(&self, session: &Self::Session) -> bool;
    fn play(&self, session: &Self::Session) -> bool;
}

struct Paused<S> {
    session: S,
    at: Instant,
    /// The player has reported the pause, so playing again is the user's doing.
    settled: bool,
}

pub struct Media<P: Player> {
    player: P,
    paused: Vec<Paused<P::Session>>,
}

impl<P: Player> Media<P> {
    pub fn new(player: P) -> Self {
        Self { player, paused: Vec::new() }
    }

    pub fn pause_all(&mut self) {
        // What plays again is listed and paused anew below, so nothing is held twice.
        self.paused.retain(|p| self.player.playback(&p.session) != Playback::Playing);
        for session in self.player.playing() {
            if self.player.pause(&session) {
                self.paused.push(Paused { session, at: Instant::now(), settled: false });
            }
        }
    }

    /// Whether `watch` has something to do.
    pub fn holding(&self) -> bool {
        !self.paused.is_empty()
    }

    /// Whether a pause may still show up. Watch closely until it does: a restart that comes
    /// before the pause was noticed looks like a pause that was ignored.
    pub fn settling(&self, now: Instant) -> bool {
        self.paused.iter().any(|p| !p.settled && now.saturating_duration_since(p.at) < IGNORED)
    }

    /// Lets go of sessions the user restarted: if they are paused later, the user did it.
    /// Call it regularly between a pause and its resume.
    pub fn watch(&mut self, now: Instant) {
        self.paused.retain_mut(|p| match self.player.playback(&p.session) {
            Playback::Paused => {
                p.settled = true;
                true
            }
            Playback::Playing => !p.settled && now.saturating_duration_since(p.at) < IGNORED,
            Playback::Changing | Playback::Other => true,
        });
    }

    /// Resumes only what `pause_all` paused and nobody has touched since.
    pub fn resume(&mut self) {
        let deadline = Instant::now() + SETTLE;
        for Paused { session, settled, .. } in self.paused.drain(..) {
            let mut playback = self.player.playback(&session);
            while (playback == Playback::Changing || (playback == Playback::Playing && !settled))
                && Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(20));
                playback = self.player.playback(&session);
            }
            let ours = match playback {
                Playback::Paused | Playback::Changing => true,
                // Without having settled, the pause may yet arrive, and this undoes it.
                Playback::Playing => !settled,
                Playback::Other => false,
            };
            if ours {
                self.player.play(&session);
            }
        }
    }
}

/// Windows system media sessions.
#[derive(Default)]
pub struct WindowsPlayer;

fn sessions() -> windows::core::Result<Vec<Session>> {
    Ok(Manager::RequestAsync()?.join()?.GetSessions()?.into_iter().collect())
}

/// `(SourceAppUserModelId, title)` of what plays right now; the title may be empty.
pub fn playing_apps() -> Vec<(String, String)> {
    let named = |session: Session| {
        let app = session.SourceAppUserModelId().ok()?.to_string();
        let title = session.TryGetMediaPropertiesAsync().and_then(|op| op.join());
        let title = title.and_then(|media| media.Title()).map(|t| t.to_string());
        Some((app, title.unwrap_or_default()))
    };
    WindowsPlayer.playing().into_iter().filter_map(named).collect()
}

/// `None` if Windows would not say.
fn status(session: &Session) -> Option<Playback> {
    Some(match session.GetPlaybackInfo().and_then(|info| info.PlaybackStatus()).ok()? {
        Status::Playing => Playback::Playing,
        Status::Paused => Playback::Paused,
        Status::Changing => Playback::Changing,
        _ => Playback::Other,
    })
}

fn any_playing(sessions: &[Option<Playback>]) -> Option<bool> {
    if sessions.contains(&Some(Playback::Playing)) {
        return Some(true);
    }
    let unsure = sessions.iter().any(|s| matches!(s, None | Some(Playback::Changing)));
    (!unsure).then_some(false)
}

/// Whether something plays right now; `None` if that is not certain.
pub fn playing() -> Option<bool> {
    any_playing(&sessions().ok()?.iter().map(status).collect::<Vec<_>>())
}

impl Player for WindowsPlayer {
    type Session = Session;

    fn playing(&self) -> Vec<Session> {
        let mut list = sessions().unwrap_or_default();
        list.retain(|session| self.playback(session) == Playback::Playing);
        list
    }

    fn playback(&self, session: &Session) -> Playback {
        status(session).unwrap_or(Playback::Other)
    }

    fn pause(&self, session: &Session) -> bool {
        session.TryPauseAsync().and_then(|op| op.join()).unwrap_or(false)
    }

    fn play(&self, session: &Session) -> bool {
        session.TryPlayAsync().and_then(|op| op.join()).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Fake {
        playing: RefCell<Vec<String>>,
        /// Paused, but reported as playing for this many more queries.
        lag: Cell<u32>,
        /// Reported instead of the real state.
        stuck: Cell<Option<Playback>>,
        played: RefCell<Vec<String>>,
        refuses_pause: Vec<&'static str>,
    }

    impl Player for Fake {
        type Session = String;
        fn playing(&self) -> Vec<String> {
            self.playing.borrow().clone()
        }
        fn playback(&self, id: &String) -> Playback {
            if let Some(stuck) = self.stuck.get() {
                return stuck;
            }
            let lagging = self.lag.get() > 0;
            self.lag.set(self.lag.get().saturating_sub(1));
            if lagging || self.playing.borrow().contains(id) {
                Playback::Playing
            } else {
                Playback::Paused
            }
        }
        fn pause(&self, id: &String) -> bool {
            if self.refuses_pause.contains(&id.as_str()) {
                return false;
            }
            self.playing.borrow_mut().retain(|p| p != id);
            true
        }
        fn play(&self, id: &String) -> bool {
            self.played.borrow_mut().push(id.to_owned());
            self.playing.borrow_mut().push(id.to_owned());
            true
        }
    }

    fn media(playing: &[&str], refuses_pause: Vec<&'static str>) -> Media<Fake> {
        Media::new(Fake {
            playing: RefCell::new(playing.iter().map(|s| s.to_string()).collect()),
            refuses_pause,
            ..Fake::default()
        })
    }

    #[test]
    fn resumes_only_what_it_paused() {
        let mut m = media(&["a"], vec![]);
        m.pause_all();
        // "b" was never playing, so it was paused by the user and must stay so.
        m.resume();
        assert_eq!(*m.player.played.borrow(), ["a"]);
        m.resume();
        assert_eq!(*m.player.played.borrow(), ["a"]);
    }

    #[test]
    fn resume_waits_for_a_late_pause() {
        let mut m = media(&["a"], vec![]);
        m.pause_all();
        m.player.lag.set(3);
        m.resume();
        assert_eq!((m.player.lag.get(), m.player.played.borrow().len()), (0, 1));
    }

    #[test]
    fn resume_undoes_a_pause_that_never_showed_up() {
        let mut m = media(&["a"], vec![]);
        m.pause_all();
        m.player.lag.set(u32::MAX);
        m.resume();
        assert_eq!(*m.player.played.borrow(), ["a"]);
    }

    #[test]
    fn paused_by_the_user_after_a_restart_stays_paused() {
        let mut m = media(&["a"], vec![]);
        m.pause_all();
        m.watch(Instant::now());
        assert!(m.holding());
        m.player.playing.borrow_mut().push("a".into());
        m.watch(Instant::now());
        m.player.playing.borrow_mut().clear();
        m.resume();
        assert!(m.player.played.borrow().is_empty());
    }

    #[test]
    fn restarted_by_the_user_is_left_alone() {
        let mut m = media(&["a"], vec![]);
        m.pause_all();
        m.watch(Instant::now());
        m.player.playing.borrow_mut().push("a".into());
        m.resume();
        assert!(m.player.played.borrow().is_empty());
    }

    #[test]
    fn ignored_pause_is_given_up() {
        let mut m = media(&["a"], vec![]);
        m.pause_all();
        m.player.lag.set(2);
        m.watch(Instant::now());
        assert!(m.holding());
        m.watch(Instant::now() + IGNORED);
        assert!(!m.holding());
    }

    #[test]
    fn paused_by_the_user_after_an_ignored_pause_stays_paused() {
        let mut m = media(&["a"], vec![]);
        m.pause_all();
        m.player.stuck.set(Some(Playback::Playing));
        m.watch(Instant::now() + Duration::from_secs(1));
        m.player.stuck.set(None); // the user pauses it
        m.watch(Instant::now() + Duration::from_secs(2));
        m.resume();
        assert!(m.player.played.borrow().is_empty());
    }

    #[test]
    fn settling_ends_with_the_pause_or_in_time() {
        let mut m = media(&["a"], vec![]);
        assert!(!m.settling(Instant::now()));
        m.pause_all();
        assert!(m.settling(Instant::now()));
        assert!(!m.settling(Instant::now() + IGNORED));
        m.watch(Instant::now());
        assert!(m.holding() && !m.settling(Instant::now()));
    }

    #[test]
    fn changing_player_is_still_resumed() {
        for settled in [false, true] {
            let mut m = media(&["a"], vec![]);
            m.pause_all();
            if settled {
                m.watch(Instant::now());
            }
            m.player.stuck.set(Some(Playback::Changing));
            m.watch(Instant::now() + IGNORED);
            m.resume();
            assert_eq!(*m.player.played.borrow(), ["a"]);
        }
    }

    #[test]
    fn closed_session_is_dropped_at_once() {
        let mut m = media(&["a"], vec![]);
        m.pause_all();
        m.player.stuck.set(Some(Playback::Other));
        let start = Instant::now();
        m.resume();
        assert!(start.elapsed() < SETTLE / 2);
        assert!(m.player.played.borrow().is_empty());
    }

    #[test]
    fn pausing_again_holds_each_session_once() {
        let mut m = media(&["a", "b"], vec![]);
        m.pause_all();
        m.player.playing.borrow_mut().push("a".into());
        m.pause_all();
        assert_eq!(m.paused.len(), 2);
    }

    #[test]
    fn nothing_plays_only_if_every_session_says_so() {
        use Playback::*;
        assert_eq!(any_playing(&[]), Some(false));
        assert_eq!(any_playing(&[Some(Paused), Some(Other)]), Some(false));
        assert_eq!(any_playing(&[None, Some(Changing), Some(Playing)]), Some(true));
        for unsure in [None, Some(Changing)] {
            assert_eq!(any_playing(&[Some(Paused), unsure]), None);
        }
    }

    #[test]
    fn nothing_playing_does_nothing() {
        let mut m = media(&[], vec![]);
        m.pause_all();
        m.resume();
        assert!(m.player.played.borrow().is_empty());
    }

    #[test]
    fn pause_twice_resumes_once() {
        let mut m = media(&["a"], vec![]);
        m.pause_all();
        m.pause_all();
        // The user restarts it and a second alert pauses it again.
        m.player.playing.borrow_mut().push("a".into());
        m.pause_all();
        m.resume();
        assert_eq!(*m.player.played.borrow(), ["a"]);
    }

    #[test]
    fn failed_pause_is_not_resumed() {
        let mut m = media(&["a", "b"], vec!["a"]);
        m.pause_all();
        m.resume();
        assert_eq!(*m.player.played.borrow(), ["b"]);
    }
}
