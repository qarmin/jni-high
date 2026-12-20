//! The probe has no screen: the step to run is the first line of `files/step` in the app's directory (written with
//! `adb shell run-as <package> ...`, see `scripts/android_probe_step.sh`); without it the non-interactive steps run.
//! Every result is logged with the tag `probe`.

use std::time::Duration;

use jni_high::{
    BridgeResult,
    android::{
        activity, activity_result, connectivity, device, documents, insets, locale, notifications, permissions, share,
        system_bars, vibration,
    },
    android_bridge,
};

android_bridge! {
    dex = include_bytes!(concat!(env!("OUT_DIR"), "/probe.dex")),

    class ProbeInfo {
        java_name = "io.github.jni_high.probe.ProbeInfo",

        static fn describe(greeting: &str) -> String;
    }
}

const START_DELAY: Duration = Duration::from_secs(4);
const STEP_FILE: &str = "step";
const SUITE_STEP: &str = "suite";
const POLL: Duration = Duration::from_secs(2);
const POLL_LIMIT: u32 = 40;
const BUZZ_MS: u64 = 600;
const PICKED_DIRECTORY: &str = "picked";

fn report<T: std::fmt::Debug>(step: &str, result: BridgeResult<T>) {
    match result {
        Ok(value) => log::info!("{step}: {value:?}"),
        Err(error) => log::warn!("{step}: FAILED {error}"),
    }
}

pub fn run() {
    std::thread::sleep(START_DELAY);
    let step = activity::files_dir()
        .ok()
        .and_then(|dir| std::fs::read_to_string(dir.join(STEP_FILE)).ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_default();
    log::info!("probe: step '{step}'");
    if step.starts_with(SUITE_STEP) {
        crate::suite::run(&crate::suite::Expect::parse(&step));
        log::info!("probe: done");
        return;
    }
    match step.as_str() {
        "multi" => multi(),
        "allfiles" => all_files(),
        "notify" => notify(),
        "buzz" => buzz(),
        "bars" => bars(),
        "directory" => report("pick_directory", activity_result::pick_directory()),
        "share" => report("share_file", share_a_file()),
        _ => basics(),
    }
    log::info!("probe: done");
}

fn basics() {
    report("sdk_int", device::sdk_int());
    report("device", device::info());
    report("insets", insets::insets());
    report("locale", locale::system_locale_tag());
    report("connected", connectivity::is_connected());
    report("network", connectivity::active_type());
    report("foreground", activity::is_in_foreground());
    report("cache_dir", activity::cache_dir());
    report("notifications_enabled", notifications::are_enabled());
    report("generated_bridge", ProbeInfo::describe("hello"));
}

fn multi() {
    let Ok(cache) = activity::cache_dir() else {
        log::warn!("multi: no cache dir");
        return;
    };
    let target = cache.join(PICKED_DIRECTORY);
    log::info!("multi: choose TWO files");
    report(
        "pick_two",
        documents::pick_files(documents::ANY_MIME_TYPE, true, &target),
    );
    log::info!("multi: choose the SAME files again (names must get a number)");
    report(
        "pick_again",
        documents::pick_files(documents::ANY_MIME_TYPE, true, &target),
    );
}

fn all_files() {
    report("before", permissions::has_all_files_access());
    report("open_settings", permissions::request_all_files_access());
    for _ in 0..POLL_LIMIT {
        std::thread::sleep(POLL);
        if matches!(permissions::has_all_files_access(), Ok(true)) {
            log::info!("all_files_access: GRANTED");
            return;
        }
    }
    log::warn!("all_files_access: still not granted");
}

fn notify() {
    report(
        "send",
        notifications::try_send("jni-high probe", "A test notification", "probe", "Probe", 1),
    );
}

fn buzz() {
    report("debug_info", vibration::debug_info());
    report("vibrate", vibration::vibrate(BUZZ_MS));
    std::thread::sleep(Duration::from_secs(2));
    report("click", vibration::click());
    std::thread::sleep(Duration::from_secs(2));
    report("haptic_tick", vibration::haptic_tick());
}

fn bars() {
    report("dark_icons", system_bars::set_light(true));
    std::thread::sleep(Duration::from_secs(6));
    report("light_icons", system_bars::set_light(false));
    std::thread::sleep(Duration::from_secs(6));
}

fn share_a_file() -> BridgeResult<()> {
    let path = activity::cache_dir()?.join("probe.txt");
    std::fs::write(&path, "shared by the jni-high probe\n")?;
    share::file(&path, "text/plain")
}
