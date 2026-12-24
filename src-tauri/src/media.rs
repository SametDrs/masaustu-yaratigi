//! Pausing and resuming media. `WindowsPlayer` blocks on WinRT calls: never use it on the UI thread.

use std::sync::{Mutex, PoisonError};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

pub trait Player {
    /// Ids of the sessions that are playing right now.
    fn playing(&self) -> Vec<String>;
    fn pause(&self, id: &str) -> bool;
    /// Resumes a session that is still paused.
    fn play(&self, id: &str) -> bool;
}

pub struct Media<P: Player> {
    player: P,
    paused: Vec<String>,
}

impl<P: Player> Media<P> {
    pub fn new(player: P) -> Self {
        Self { player, paused: Vec::new() }
    }

    pub fn pause_all(&mut self) {
        for id in self.player.playing() {
            if self.player.pause(&id) && !self.paused.contains(&id) {
                self.paused.push(id);
            }
        }
    }

    /// Resumes only what `pause_all` paused.
    pub fn resume(&mut self) {
        for id in self.paused.drain(..) {
            self.player.play(&id);
        }
    }
}

#[derive(Default)]
struct Known {
    next: u64,
    sessions: Vec<(String, Session)>,
}

/// Windows system media sessions. Two sessions of one app get different ids.
#[derive(Default)]
pub struct WindowsPlayer {
    known: Mutex<Known>,
}

fn status(session: &Session) -> windows::core::Result<Status> {
    session.GetPlaybackInfo()?.PlaybackStatus()
}

fn sessions() -> windows::core::Result<Vec<Session>> {
    Ok(Manager::RequestAsync()?.join()?.GetSessions()?.into_iter().collect())
}

impl WindowsPlayer {
    fn session(&self, id: &str) -> Option<Session> {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.sessions.iter().find(|(i, _)| i == id).map(|(_, s)| s.clone())
    }
}

impl Player for WindowsPlayer {
    fn playing(&self) -> Vec<String> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let mut ids = Vec::new();
        for session in sessions().unwrap_or_default() {
            if status(&session).ok() != Some(Status::Playing) {
                continue;
            }
            let id = match known.sessions.iter().find(|(_, s)| *s == session) {
                Some((id, _)) => id.clone(),
                None => {
                    known.next += 1;
                    let app = session.SourceAppUserModelId().unwrap_or_default();
                    let id = format!("{app}#{}", known.next);
                    known.sessions.push((id.clone(), session));
                    id
                }
            };
            ids.push(id);
        }
        ids
    }

    fn pause(&self, id: &str) -> bool {
        self.session(id)
            .is_some_and(|s| s.TryPauseAsync().and_then(|op| op.join()).unwrap_or(false))
    }

    fn play(&self, id: &str) -> bool {
        self.session(id).is_some_and(|s| {
            // Closed or already playing again: leave it alone.
            status(&s).ok() == Some(Status::Paused)
                && s.TryPlayAsync().and_then(|op| op.join()).unwrap_or(false)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Fake {
        playing: RefCell<Vec<String>>,
        played: RefCell<Vec<String>>,
        refuses_pause: Vec<&'static str>,
    }

    impl Player for Fake {
        fn playing(&self) -> Vec<String> {
            self.playing.borrow().clone()
        }
        fn pause(&self, id: &str) -> bool {
            if self.refuses_pause.contains(&id) {
                return false;
            }
            self.playing.borrow_mut().retain(|p| p != id);
            true
        }
        fn play(&self, id: &str) -> bool {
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
