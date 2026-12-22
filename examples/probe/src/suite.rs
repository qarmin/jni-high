//! The automatic checks of `scripts/android_device_test.sh`. Every case logs one line that the script parses:
//! `CASE <name> PASS|FAIL <detail>`, `NEEDS <what the person at the device must do>` before a case that waits for a
//! tap, and `SUITE_DONE pass=<n> fail=<n>` last. The script sets what the run expects in the step file.

use std::{
    fmt::Debug,
    fs::File,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

use jni_high::{
    BridgeResult,
    android::{
        activity, activity_result, clipboard, connectivity, device, documents, insets, locale, notifications,
        permissions, share, system_bars, vibration,
    },
};

const NOTIFICATIONS: &str = "android.permission.POST_NOTIFICATIONS";
const NOTIFICATIONS_FROM_SDK: i32 = 33;
const ZEROES: usize = 1024 * 1024;
const LARGE_SHARE_LIMIT: Duration = Duration::from_secs(180);
const DIALOG_WAIT: Duration = Duration::from_secs(90);
const CHOOSER_PAUSE: Duration = Duration::from_secs(3);
const PICK_COPY_DIRECTORY: &str = "suite_picked";
const STARTUP_ASYNC_LIMIT: Duration = Duration::from_millis(200);
const STARTUP_BLOCKING_LIMIT: Duration = Duration::from_secs(4);
const ALL_FILES_POLL: Duration = Duration::from_millis(500);
const LARGE_FILE: &str = "jni_high_large.bin";

/// What the script expects of this run.
pub struct Expect {
    pub notifications_granted: bool,
    pub large_mb: usize,
    pub interactive: bool,
    /// A person is at the device: the dialogs that no program can answer (the all files access screen) are included.
    pub manual: bool,
}

impl Expect {
    pub fn parse(lines: &str) -> Self {
        let value = |key: &str| {
            lines
                .lines()
                .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
                .map(str::trim)
        };
        Self {
            notifications_granted: value("notifications") == Some("granted"),
            large_mb: value("large_mb").and_then(|text| text.parse().ok()).unwrap_or(0),
            interactive: value("interactive") == Some("yes"),
            manual: value("manual") == Some("yes"),
        }
    }
}

#[derive(Default)]
struct Tally {
    pass: u32,
    fail: u32,
}

impl Tally {
    fn check(&mut self, name: &str, ok: bool, detail: &str) {
        if ok {
            self.pass += 1;
            log::info!("CASE {name} PASS {detail}");
        } else {
            self.fail += 1;
            log::warn!("CASE {name} FAIL {detail}");
        }
    }

    fn result<T: Debug>(&mut self, name: &str, result: BridgeResult<T>) {
        match result {
            Ok(value) => self.check(name, true, &format!("{value:?}")),
            Err(error) => self.check(name, false, &error.to_string()),
        }
    }
}

pub fn run(expect: &Expect) {
    let mut tally = Tally::default();
    basics(&mut tally);
    startup(&mut tally);
    permission_state(&mut tally, expect);
    ui_calls(&mut tally);
    if expect.large_mb > 0 {
        large_share(&mut tally, expect.large_mb);
    }
    if expect.interactive {
        interactive(&mut tally, expect.manual);
    }
    log::info!("SUITE_DONE pass={} fail={}", tally.pass, tally.fail);
}

fn basics(tally: &mut Tally) {
    tally.result("sdk_int", device::sdk_int());
    tally.result("device_info", device::info());
    tally.result("is_emulator", device::is_emulator());
    tally.result("insets", insets::insets());
    tally.result("locale", locale::system_locale_tag());
    tally.result("connectivity", connectivity::is_connected());
    tally.result("network_type", connectivity::active_type());
    tally.result("foreground", activity::is_in_foreground());
    tally.result("files_dir", activity::files_dir());
    tally.result("cache_dir", activity::cache_dir());
    let text = "jni-high suite";
    let round_trip = clipboard::set_text("suite", text).and_then(|()| clipboard::get_text());
    match round_trip {
        Ok(read) => tally.check(
            "clipboard_round_trip",
            read.as_deref() == Some(text),
            &format!("{read:?}"),
        ),
        Err(error) => tally.check("clipboard_round_trip", false, &error.to_string()),
    }
}

/// The calls of `android_main` before the window exists: the asynchronous one must not wait, the one that waits must still be answered before its timeout.
fn startup(tally: &mut Tally) {
    let Some(result) = crate::startup::result() else {
        tally.check("startup_measured", false, "the measurement did not finish");
        return;
    };
    tally.check(
        "startup_async_call_returns_at_once",
        result.async_ok && result.async_call < STARTUP_ASYNC_LIMIT,
        &format!("{:?}, ok={}", result.async_call, result.async_ok),
    );
    tally.check(
        "startup_blocking_call_is_answered",
        result.blocking_ok && result.blocking_call < STARTUP_BLOCKING_LIMIT,
        &format!("{:?}, ok={}", result.blocking_call, result.blocking_ok),
    );
}

/// What `adb shell pm grant` or `pm revoke` did must show in what the bridge reports.
fn permission_state(tally: &mut Tally, expect: &Expect) {
    let sdk = device::sdk_int().unwrap_or(0);
    if sdk >= NOTIFICATIONS_FROM_SDK {
        match permissions::is_granted(NOTIFICATIONS) {
            Ok(granted) => tally.check(
                "notifications_permission_matches",
                granted == expect.notifications_granted,
                &format!("granted={granted} expected={}", expect.notifications_granted),
            ),
            Err(error) => tally.check("notifications_permission_matches", false, &error.to_string()),
        }
        match notifications::are_enabled() {
            Ok(enabled) => tally.check(
                "notifications_enabled_matches",
                enabled == expect.notifications_granted,
                &format!("enabled={enabled} expected={}", expect.notifications_granted),
            ),
            Err(error) => tally.check("notifications_enabled_matches", false, &error.to_string()),
        }
    }
    let sent = notifications::try_send("jni-high suite", "A test notification", "suite", "Suite", 1);
    // Without the permission the system drops the notification; the call itself must not panic or hang.
    tally.check(
        "notification_send",
        sent.is_ok() || !expect.notifications_granted,
        &format!("{sent:?}"),
    );
    tally.result("all_files_access_state", permissions::has_all_files_access());
}

/// Calls that only show something: the check is that they return, the script closes what they open.
fn ui_calls(tally: &mut Tally) {
    tally.result("vibrate", vibration::vibrate(100));
    tally.result("click", vibration::click());
    tally.result("haptic_tick", vibration::haptic_tick());
    tally.result("system_bars", system_bars::set_light(false));
    tally.result("share_text", share::text(Some("suite"), "shared by the jni-high suite"));
    std::thread::sleep(CHOOSER_PAUSE);
    let small = activity::cache_dir().and_then(|dir| {
        let path = dir.join("suite_small.txt");
        std::fs::write(&path, "shared by the jni-high suite\n")?;
        share::file(&path, "text/plain")
    });
    tally.result("share_small_file", small);
    std::thread::sleep(CHOOSER_PAUSE);
}

/// A file larger than the Java heap: the copy used to keep a Java array per chunk and ended in `OutOfMemoryError`.
fn large_share(tally: &mut Tally, megabytes: usize) {
    let outcome = activity::cache_dir().and_then(|dir| {
        let path = dir.join(LARGE_FILE);
        write_zeroes(&path, megabytes)?;
        let started = Instant::now();
        let shared = share::file(&path, "application/octet-stream");
        let _ = std::fs::remove_file(&path);
        shared.map(|()| started.elapsed())
    });
    match outcome {
        Ok(elapsed) => tally.check(
            "share_large_file",
            elapsed < LARGE_SHARE_LIMIT,
            &format!("{megabytes} MB in {:.1} s", elapsed.as_secs_f64()),
        ),
        Err(error) => tally.check("share_large_file", false, &error.to_string()),
    }
}

fn write_zeroes(path: &Path, megabytes: usize) -> BridgeResult<()> {
    let mut file = File::create(path)?;
    let chunk = vec![0_u8; ZEROES];
    for _ in 0..megabytes {
        file.write_all(&chunk)?;
    }
    Ok(())
}

/// Cases that wait for a person; each one says what to do first.
fn interactive(tally: &mut Tally, manual: bool) {
    log::info!("NEEDS in the permission dialog that opens, tap Allow");
    match permissions_answer() {
        Some(true) => tally.check("permission_dialog_allow", true, "granted"),
        Some(false) => tally.check("permission_dialog_allow", false, "denied"),
        None => tally.check("permission_dialog_allow", false, "no answer in time"),
    }
    if manual {
        log::info!("NEEDS on the settings screen that opens, switch on All files access for the probe and go back");
        all_files_answer(tally);
    }
    log::info!("NEEDS in the file chooser, pick any one file");
    let target = activity::cache_dir().map(|dir| dir.join(PICK_COPY_DIRECTORY));
    match target {
        Ok(target) => {
            let picked = documents::pick_files(documents::ANY_MIME_TYPE, false, &target);
            tally.check(
                "pick_one_file",
                picked
                    .as_ref()
                    .is_ok_and(|files| files.len() == 1 && files.iter().all(|file| file.exists())),
                &format!("{picked:?}"),
            );
        }
        Err(error) => tally.check("pick_one_file", false, &error.to_string()),
    }
    log::info!("NEEDS in the directory chooser, pick any folder and confirm");
    let directory = activity_result::pick_directory();
    tally.check(
        "pick_directory",
        matches!(directory, Ok(Some(_))),
        &format!("{directory:?}"),
    );
}

fn all_files_answer(tally: &mut Tally) {
    if let Err(error) = permissions::request_all_files_access() {
        tally.check("all_files_access_dialog", false, &error.to_string());
        return;
    }
    let started = Instant::now();
    while started.elapsed() < DIALOG_WAIT {
        if matches!(permissions::has_all_files_access(), Ok(true)) {
            tally.check("all_files_access_dialog", true, "granted");
            return;
        }
        std::thread::sleep(ALL_FILES_POLL);
    }
    tally.check("all_files_access_dialog", false, "not granted in time");
}

fn permissions_answer() -> Option<bool> {
    let receiver = activity_result::request_permissions_for_result(&[NOTIFICATIONS]).ok()?;
    let outcome = receiver.recv_timeout(DIALOG_WAIT).ok()?;
    Some(outcome.granted.iter().all(|(_, granted)| *granted))
}
