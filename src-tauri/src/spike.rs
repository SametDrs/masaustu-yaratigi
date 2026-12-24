//! Temporary shortcuts for the Task 1 spike. Delete this file and its two lines in lib.rs.
//! Ctrl+Alt+P pauses playing media, Ctrl+Alt+R resumes what P paused, Ctrl+Alt+Q quits.

use std::sync::{Arc, Mutex};

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

type Paused = Arc<Mutex<Vec<Session>>>;

pub fn register(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let key = |code| Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), code);
    let (pause_key, resume_key, quit_key) = (key(Code::KeyP), key(Code::KeyR), key(Code::KeyQ));
    let paused = Paused::default();

    app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(move |app, shortcut, event| {
                if event.state() != ShortcutState::Pressed {
                    return;
                }
                if *shortcut == quit_key {
                    println!("spike: quit");
                    app.exit(0);
                    return;
                }
                let resume_requested = *shortcut == resume_key;
                let paused = paused.clone();
                // WinRT calls block, so keep them off the UI thread.
                std::thread::spawn(move || {
                    let result = if resume_requested {
                        resume(&paused)
                    } else {
                        pause(&paused)
                    };
                    if let Err(error) = result {
                        println!("spike: media error: {error}");
                    }
                });
            })
            .build(),
    )?;

    // A shortcut taken by another program must not stop the others.
    for shortcut in [pause_key, resume_key, quit_key] {
        match app.global_shortcut().register(shortcut) {
            Ok(()) => println!("spike: registered {shortcut}"),
            Err(error) => println!("spike: cannot register {shortcut}: {error}"),
        }
    }
    Ok(())
}

fn name(session: &Session) -> String {
    session
        .SourceAppUserModelId()
        .map(|id| id.to_string())
        .unwrap_or_else(|_| "?".into())
}

fn status(session: &Session) -> windows::core::Result<Status> {
    session.GetPlaybackInfo()?.PlaybackStatus()
}

fn pause(paused: &Paused) -> windows::core::Result<()> {
    let mut paused = paused.lock().unwrap_or_else(|e| e.into_inner());
    let sessions = Manager::RequestAsync()?.join()?.GetSessions()?;
    let mut count = 0;
    for session in sessions {
        if status(&session).ok() != Some(Status::Playing) {
            continue;
        }
        let ok = session.TryPauseAsync()?.join()?;
        println!("spike: pause {} -> {ok}", name(&session));
        if ok {
            paused.push(session);
            count += 1;
        }
    }
    println!("spike: paused {count} session(s)");
    Ok(())
}

fn resume(paused: &Paused) -> windows::core::Result<()> {
    let mut paused = paused.lock().unwrap_or_else(|e| e.into_inner());
    println!("spike: resuming {} session(s)", paused.len());
    for session in paused.drain(..) {
        // Skip sessions that are gone or no longer paused.
        if status(&session).ok() != Some(Status::Paused) {
            println!("spike: skip {} (not paused any more)", name(&session));
            continue;
        }
        match session.TryPlayAsync().and_then(|op| op.join()) {
            Ok(ok) => println!("spike: resume {} -> {ok}", name(&session)),
            Err(error) => println!("spike: resume {} failed: {error}", name(&session)),
        }
    }
    Ok(())
}
