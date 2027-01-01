//! The vocabulary of the media service (`android::media`), kept free of Android types so that it can be tested on the host.

/// How a loss of audio focus should be answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusLoss {
    /// Another app took over for good: pause and stay paused.
    Permanent,
    /// A call or an alarm: pause and play on again at `Event::FocusGained`.
    Transient,
    /// A short sound over the music: lower the volume, or pause, and restore at `Event::FocusGained`.
    CanDuck,
}

/// What the session, the notification, the audio focus or the headphones asked of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Play,
    Pause,
    Next,
    Previous,
    Stop,
    SeekTo {
        position_ms: i64,
    },
    FocusLost(FocusLoss),
    FocusGained,
    /// The headphones were unplugged or the Bluetooth link dropped: pause, so that the speaker does not take over.
    BecomingNoisy,
}

const PLAY: i32 = 1;
const PAUSE: i32 = 2;
const NEXT: i32 = 3;
const PREVIOUS: i32 = 4;
const STOP: i32 = 5;
const SEEK: i32 = 6;
const FOCUS_LOST: i32 = 7;
const FOCUS_GAINED: i32 = 8;
const BECOMING_NOISY: i32 = 9;
const LOSS_PERMANENT: i64 = 0;
const LOSS_TRANSIENT: i64 = 1;
const LOSS_CAN_DUCK: i64 = 2;

impl Event {
    /// The event of a code and its argument as `MediaService.java` sends them; `None` for a code it does not know.
    pub fn from_code(code: i32, arg: i64) -> Option<Self> {
        Some(match code {
            PLAY => Self::Play,
            PAUSE => Self::Pause,
            NEXT => Self::Next,
            PREVIOUS => Self::Previous,
            STOP => Self::Stop,
            SEEK => Self::SeekTo { position_ms: arg },
            FOCUS_LOST => Self::FocusLost(match arg {
                LOSS_PERMANENT => FocusLoss::Permanent,
                LOSS_TRANSIENT => FocusLoss::Transient,
                LOSS_CAN_DUCK => FocusLoss::CanDuck,
                _ => return None,
            }),
            FOCUS_GAINED => Self::FocusGained,
            BECOMING_NOISY => Self::BecomingNoisy,
            _ => return None,
        })
    }
}

/// What the session and the notification show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_of_the_java_side_become_events() {
        assert_eq!(Event::from_code(1, 0), Some(Event::Play));
        assert_eq!(Event::from_code(5, 0), Some(Event::Stop));
        assert_eq!(Event::from_code(6, 61_000), Some(Event::SeekTo { position_ms: 61_000 }));
        assert_eq!(Event::from_code(7, 1), Some(Event::FocusLost(FocusLoss::Transient)));
        assert_eq!(Event::from_code(9, 0), Some(Event::BecomingNoisy));
    }

    #[test]
    fn unknown_codes_and_losses_are_ignored() {
        assert_eq!(Event::from_code(0, 0), None);
        assert_eq!(Event::from_code(99, 0), None);
        assert_eq!(Event::from_code(7, 9), None);
    }
}
