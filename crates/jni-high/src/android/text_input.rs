//! An input method connection for an app on `NativeActivity`, which has no Java code of its own and so never hears a
//! keyboard that composes text (`Gboard`, `SwiftKey`, every CJK method): without this, characters outside the plain key
//! map (Polish letters, emoji, a swipe typed word) do not reach the app at all.
//!
//! A one pixel view (`java/io/github/jni_high/TextInput.java`, in the dex of this crate) takes the focus while the app
//! edits text and gives the keyboard a connection to it. What the keyboard does arrives as [`Event`]s on the Java main
//! thread (`set_handler`); the app applies them to its field and tells the keyboard the result with [`update`], which
//! the bridge takes only once the app has processed every event it was sent (`processed`), so that a late state never
//! overwrites text the keyboard has just typed. Offsets are UTF-16 units, as Java counts them.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::{BridgeResult, android_bridge};

/// `InputType.TYPE_CLASS_TEXT`.
const TYPE_TEXT: i32 = 0x1;
/// `InputType.TYPE_TEXT_FLAG_MULTI_LINE`.
const TYPE_MULTI_LINE: i32 = 0x2_0000;
/// `InputType.TYPE_CLASS_NUMBER`, `TYPE_CLASS_PHONE` and the variations of the text class.
const TYPE_NUMBER: i32 = 0x2;
const TYPE_PHONE: i32 = 0x3;
const NUMBER_DECIMAL_SIGNED: i32 = 0x2000 | 0x1000;
const FLAG_CAP_SENTENCES: i32 = 0x4000;
const VARIATION_URL: i32 = 0x10;
const VARIATION_EMAIL: i32 = 0x20;
const VARIATION_PASSWORD: i32 = 0x80;
/// `EditorInfo.IME_ACTION_NONE` (Enter types a line break) and `IME_ACTION_DONE`.
const ACTION_NONE: i32 = 0x1;
const ACTION_DONE: i32 = 0x6;

const KIND_COMMIT: i32 = 0;
const KIND_COMPOSING: i32 = 1;
const KIND_FINISH: i32 = 2;
const KIND_DELETE: i32 = 3;
const KIND_KEY: i32 = 4;
const KIND_ACTION: i32 = 5;
const KIND_SELECT: i32 = 6;
const KIND_REGION: i32 = 7;
const NO_RANGE: i32 = -1;

android_bridge! {
    dex = include_bytes!("../../dex/jni_high.dex"),

    class TextInputBridge {
        java_name = "io.github.jni_high.TextInput",

        static fn show(text: &str, start: i32, end: i32, compose_start: i32, compose_end: i32, input_type: i32, action: i32, processed: i64);
        static fn update(text: &str, start: i32, end: i32, compose_start: i32, compose_end: i32, processed: i64);
        static fn hide();

        callback fn deliver(kind: i32, text: String, first: i32, second: i32);
    }
}

/// What the keyboard did to the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Final text typed at the caret; it replaces the composing text or the selection.
    Commit(String),
    /// Text the keyboard is still composing (underlined); it replaces the previous composing text. Empty ends it.
    Composing(String),
    /// The composing text is final as it stands.
    FinishComposing,
    /// Characters removed around the caret, in UTF-16 units.
    Delete { before: u32, after: u32 },
    /// A key without a character: an Android key code (`KeyEvent.KEYCODE_*`).
    Key(i32),
    /// The action key of the keyboard (`EditorInfo.IME_ACTION_*`).
    Action(i32),
    /// The keyboard moved the selection (a cursor swipe over the space bar), in UTF-16 units of the state it was told.
    Select { start: u32, end: u32 },
    /// The keyboard wants the text between these offsets to be composed again (a word it edits after a backspace).
    Region { start: u32, end: u32 },
}

/// What a field is for; the keyboard shows the matching layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Text,
    Number,
    /// Digits with a decimal separator and a sign.
    Decimal,
    Email,
    Url,
    Phone,
    /// No suggestions and no learning; the keyboard may hide what is typed.
    Password,
}

impl Kind {
    const fn input_type(self, multiline: bool, capitalize: bool) -> i32 {
        let mut text = if multiline {
            TYPE_TEXT | TYPE_MULTI_LINE
        } else {
            TYPE_TEXT
        };
        if capitalize {
            text |= FLAG_CAP_SENTENCES;
        }
        match self {
            Self::Text => text,
            Self::Number => TYPE_NUMBER,
            Self::Decimal => TYPE_NUMBER | NUMBER_DECIMAL_SIGNED,
            Self::Email => text | VARIATION_EMAIL,
            Self::Url => text | VARIATION_URL,
            Self::Phone => TYPE_PHONE,
            Self::Password => TYPE_TEXT | VARIATION_PASSWORD,
        }
    }
}

/// The field the keyboard types into, as the app has it. Offsets are UTF-16 units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// The whole text, with what is being composed in it.
    pub text: String,
    pub selection: (u32, u32),
    pub composing: Option<(u32, u32)>,
    pub multiline: bool,
    pub kind: Kind,
    /// The keyboard starts sentences with a capital.
    pub capitalize: bool,
}

static PROCESSED: AtomicU64 = AtomicU64::new(0);

/// Sets what receives the events; it runs on the Java main thread and must not block, only hand the event on. Call
/// once, before `show`.
pub fn set_handler(handler: impl Fn(Event) + Send + Sync + 'static) {
    TextInputBridge::set_deliver(move |kind, text, first, second| {
        if let Some(event) = event_of(kind, text, first, second) {
            handler(event);
        }
    });
}

/// The app has applied one more event; `show` and `update` pass this count to the bridge.
pub fn event_processed() {
    PROCESSED.fetch_add(1, Ordering::AcqRel);
}

/// A text field got the focus: the keyboard shows and connects to it.
///
/// # Errors
///
/// A missing Android context, or Java refusing the call.
pub fn show(state: &State) -> BridgeResult<()> {
    let (start, end) = offsets(state.selection);
    let (compose_start, compose_end) = state.composing.map_or((NO_RANGE, NO_RANGE), offsets);
    let kind = state.kind.input_type(state.multiline, state.capitalize);
    let action = if state.multiline { ACTION_NONE } else { ACTION_DONE };
    TextInputBridge::show(
        &state.text,
        start,
        end,
        compose_start,
        compose_end,
        kind,
        action,
        processed(),
    )
}

/// The field changed on the app's side (or answered an event): the keyboard is told the text and the selection.
///
/// # Errors
///
/// As `show`.
pub fn update(state: &State) -> BridgeResult<()> {
    let (start, end) = offsets(state.selection);
    let (compose_start, compose_end) = state.composing.map_or((NO_RANGE, NO_RANGE), offsets);
    TextInputBridge::update(&state.text, start, end, compose_start, compose_end, processed())
}

/// The text field lost the focus: the keyboard goes away.
///
/// # Errors
///
/// As `show`.
pub fn hide() -> BridgeResult<()> {
    TextInputBridge::hide()
}

fn processed() -> i64 {
    i64::try_from(PROCESSED.load(Ordering::Acquire)).unwrap_or(i64::MAX)
}

fn offsets((first, second): (u32, u32)) -> (i32, i32) {
    (
        i32::try_from(first).unwrap_or(i32::MAX),
        i32::try_from(second).unwrap_or(i32::MAX),
    )
}

fn event_of(kind: i32, text: String, first: i32, second: i32) -> Option<Event> {
    let offset = |value: i32| u32::try_from(value).unwrap_or(0);
    Some(match kind {
        KIND_COMMIT => Event::Commit(text),
        KIND_COMPOSING => Event::Composing(text),
        KIND_FINISH => Event::FinishComposing,
        KIND_DELETE => Event::Delete {
            before: offset(first),
            after: offset(second),
        },
        KIND_KEY => Event::Key(first),
        KIND_ACTION => Event::Action(first),
        KIND_SELECT => Event::Select {
            start: offset(first),
            end: offset(second),
        },
        KIND_REGION => Event::Region {
            start: offset(first),
            end: offset(second),
        },
        _ => return None,
    })
}
