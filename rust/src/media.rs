//! Pause / resume whatever is playing on this PC, through Windows' media sessions
//! (the same ones the volume flyout shows). Real pause and play, not a play/pause toggle.

use std::sync::Mutex;
use std::thread;

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

/// Apps (by media session id) that we paused, so only those are resumed.
static PAUSED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn manager() -> windows::core::Result<SessionManager> {
    // Ignore "already initialised" results; each worker thread joins the multithreaded apartment.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    SessionManager::RequestAsync()?.join()
}

fn pause_playing() -> windows::core::Result<Vec<String>> {
    let mut paused = Vec::new();
    for session in manager()?.GetSessions()? {
        if session.GetPlaybackInfo()?.PlaybackStatus()? == PlaybackStatus::Playing && session.TryPauseAsync()?.join()? {
            paused.push(session.SourceAppUserModelId()?.to_string());
        }
    }
    Ok(paused)
}

fn resume(ids: &[String]) -> windows::core::Result<()> {
    for session in manager()?.GetSessions()? {
        let id = session.SourceAppUserModelId()?.to_string();
        if ids.contains(&id) && session.GetPlaybackInfo()?.PlaybackStatus()? == PlaybackStatus::Paused {
            let _ = session.TryPlayAsync()?.join();
        }
    }
    Ok(())
}

/// Pause everything that is playing (off the UI thread) and remember what was paused.
pub fn pause() {
    thread::spawn(|| {
        if let Ok(ids) = pause_playing() {
            if !ids.is_empty() {
                *PAUSED.lock().unwrap() = ids;
            }
        }
    });
}

/// Resume only what [`pause`] paused, and forget it.
pub fn resume_ours() {
    let ids = std::mem::take(&mut *PAUSED.lock().unwrap());
    if !ids.is_empty() {
        thread::spawn(move || {
            let _ = resume(&ids);
        });
    }
}

/// Forget what was paused without resuming it (for example, too much time has passed).
pub fn forget() {
    PAUSED.lock().unwrap().clear();
}
