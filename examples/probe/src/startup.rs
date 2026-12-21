//! What `android_main` does before its loop runs, measured for `suite::startup`: at that moment the Java main thread
//! has no window yet, so a call that waits for it stalls (the bug of an event loop that set the system bars at startup).

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use jni_high::android::system_bars;

pub struct Startup {
    pub async_call: Duration,
    pub async_ok: bool,
    /// How long a call that waits for the main thread took when started at the same moment, on its own thread.
    pub blocking_call: Duration,
    pub blocking_ok: bool,
}

static RESULT: OnceLock<Startup> = OnceLock::new();

pub fn measure() {
    let started = Instant::now();
    let async_ok = system_bars::set_light_async(false).is_ok();
    let async_call = started.elapsed();
    let blocking = std::thread::spawn(|| {
        let started = Instant::now();
        let ok = system_bars::set_light(false).is_ok();
        (started.elapsed(), ok)
    });
    std::thread::spawn(move || {
        let (blocking_call, blocking_ok) = blocking.join().unwrap_or((Duration::MAX, false));
        let _ = RESULT.set(Startup {
            async_call,
            async_ok,
            blocking_call,
            blocking_ok,
        });
    });
}

const WAIT_LIMIT: Duration = Duration::from_secs(12);
const WAIT_STEP: Duration = Duration::from_millis(200);

/// Waits for the measurement: a blocked call ends only with the timeout of the bridge.
pub fn result() -> Option<&'static Startup> {
    let started = Instant::now();
    while RESULT.get().is_none() && started.elapsed() < WAIT_LIMIT {
        std::thread::sleep(WAIT_STEP);
    }
    RESULT.get()
}
