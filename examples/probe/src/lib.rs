//! An app that calls the jni-high helpers and logs what comes back, to check them on a device or the emulator
//! (`just probe`). Everything is logged with the tag `probe`; the chooser and permission dialogs need a tap.

#[cfg(target_os = "android")]
mod probe;

#[cfg(target_os = "android")]
mod startup;

#[cfg(target_os = "android")]
mod suite;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("probe"),
    );
    if let Err(error) = jni_high::AndroidContext::init(app.clone()) {
        log::error!("init: {error}");
        return;
    }
    startup::measure();
    std::thread::spawn(probe::run);
    loop {
        app.poll_events(Some(std::time::Duration::from_secs(1)), |_| {});
    }
}
