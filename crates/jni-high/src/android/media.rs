//! A media playback session: a foreground service with a `MediaSession`, a media style notification with transport
//! buttons, audio focus and the "becoming noisy" pause. Rust plays the sound itself (in the same process); this
//! module only shows it to the system and brings the system's buttons back as [`Event`]s.
//!
//! `MediaService` must be in the manifest, so it is not loaded at run time like the other helpers: the application
//! adds the component from `jni-high-build` (`Component::Media`) to its manifest and its `classes.dex`, and needs the
//! notification permission asked for on Android 13 (`notifications::ask_permission`).

use std::sync::{
    Mutex, PoisonError,
    mpsc::{Receiver, Sender, channel},
};

use crate::{BridgeResult, android_bridge, playback::Event, playback::NowPlaying};

android_bridge! {
    dex = app,

    class MediaService {
        java_name = "io.github.jni_high.media.MediaService",

        static fn start();
        static fn stop();
        #[no_activity]
        static fn update(title: &str, artist: &str, album: &str, playing: bool, position_ms: i64, duration_ms: i64);
        #[no_activity]
        static fn set_artwork(path: &str);

        callback fn deliver(code: i32, arg: i64);
    }
}

static EVENTS: Mutex<Option<Sender<Event>>> = Mutex::new(None);

/// The channel the events of the session arrive on, one receiver at a time (a second call replaces the first). Call
/// it before [`start`], and read it from a thread of your own.
pub fn events() -> Receiver<Event> {
    let (sender, receiver) = channel();
    *EVENTS.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    MediaService::set_deliver(|code, arg| {
        let Some(event) = Event::from_code(code, arg) else {
            log::warn!("media: unknown event {code} ({arg})");
            return;
        };
        if let Some(sender) = EVENTS.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            let _ = sender.send(event);
        }
    });
    receiver
}

/// Starts the foreground service. Call it when playback begins and the app is in the foreground (Android 12 and newer
/// refuse to start one from the background).
pub fn start() -> BridgeResult<()> {
    MediaService::start()
}

/// Stops the service and removes the notification.
pub fn stop() -> BridgeResult<()> {
    MediaService::stop()
}

/// Shows what plays now. Call it when the track or the state changes, and again after a seek; the system moves the
/// position on its own while `playing`.
pub fn update(now: &NowPlaying) -> BridgeResult<()> {
    MediaService::update(
        &now.title,
        &now.artist,
        &now.album,
        now.playing,
        now.position_ms,
        now.duration_ms,
    )
}

/// The picture of the current track from an image file, for the lock screen and the notification; `None` clears it.
pub fn set_artwork(path: Option<&str>) -> BridgeResult<()> {
    MediaService::set_artwork(path.unwrap_or_default())
}
