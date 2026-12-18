use std::time::Duration;

use jni_high::{
    android::{activity_result, device, documents, insets, notifications, permissions, share, system_bars, vibration},
    android_bridge,
};

android_bridge! {
    dex = include_bytes!(concat!(env!("OUT_DIR"), "/probe.dex")),

    class ProbeInfo {
        java_name = "io.github.jni_high.probe.ProbeInfo",

        static fn describe(greeting: &str) -> String;
    }
}

const START_DELAY: Duration = Duration::from_secs(5);

fn report<T: std::fmt::Debug>(step: &str, result: jni_high::BridgeResult<T>) {
    match result {
        Ok(value) => log::info!("{step}: {value:?}"),
        Err(error) => log::warn!("{step}: FAILED {error}"),
    }
}

pub fn run() {
    std::thread::sleep(START_DELAY);
    report("sdk_int", device::sdk_int());
    report("is_emulator", device::is_emulator());
    report("insets", insets::insets());
    report("system_bars", system_bars::set_light(true));
    report("all_files_access", permissions::has_all_files_access());
    report("haptic_tick", vibration::haptic_tick());
    report("notifications_enabled", notifications::are_enabled());
    report("generated_bridge", ProbeInfo::describe("hello"));
    report("permission_dialog", ask_notifications());
    log::info!("directory chooser: waiting for the user");
    report("pick_directory", activity_result::pick_directory());
    log::info!("document chooser: waiting for the user (choose one or two files)");
    report("pick_files", documents::pick_files(documents::ANY_MIME_TYPE, true, &std::env::temp_dir().join("picked")));
    report("share_file", share_a_file());
    log::info!("probe: done");
}

fn ask_notifications() -> jni_high::BridgeResult<Option<activity_result::PermissionOutcome>> {
    Ok(match notifications::ask_permission()? {
        Some(answer) => Some(
            answer
                .recv()
                .map_err(|_| jni_high::BridgeError::NoAnswer("the permission dialog"))?,
        ),
        None => None,
    })
}

fn share_a_file() -> jni_high::BridgeResult<()> {
    let path = std::env::temp_dir().join("probe.txt");
    std::fs::write(&path, "shared by the jni-high probe\n")?;
    share::file(&path, "text/plain")
}
