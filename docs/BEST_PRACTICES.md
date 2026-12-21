# Best practices

- Call `AndroidContext::init(app).log_err("init")` once at the start of `android_main`, before any helper; helpers return `BridgeError::ContextNotInitialized` otherwise.
- Handle `BridgeResult` at the edge of the UI code: `log_err` for fire and forget calls, a message to the user for the ones that can fail by design (`UnsupportedSdk`, `NoAnswer`).
- `start_action_for_result` and `request_permissions_for_result` return a channel; `pick_directory` and `pick_directory_uri` block on it until the user answers. Wait for an answer on a worker thread, never on the thread that runs the event loop.
- Ask for notifications with `notifications::ask_permission` (Android 13 and newer) before posting, and declare `POST_NOTIFICATIONS` in the manifest.
- For your own Java classes: put sources in `java/`, build them in `build.rs` with `jni_high_build::compile_dex`, embed the result with `include_bytes!` and load it with `AndroidContext::load_dex`; then declare calls with `android_bridge!`. `examples/probe` shows the whole path.
- Read a directory returned by `pick_directory` only after `permissions::has_all_files_access()`; otherwise use the `content://` address through a `ContentResolver`.
- Test pure logic (`storage`, answer parsing) on the host, and check anything that touches Android with `just device-test` (add a case to `examples/probe/src/suite.rs`; a case that moves much data should use a size past the 256 MB Java heap, as `share_large_file` does) or `just probe`.
- A call that copies or waits (`share::file`, the pickers) runs on a worker thread, not the UI one.
- Never call a helper that waits for the Java main thread (`system_bars::set_light`, `attach_on_main_thread`) from the thread of an event loop: the main thread answers only once the activity has a window, so at startup the call waits the whole 5 s timeout. Use `system_bars::set_light_async` or `post_on_main_thread`; the suite checks both (`startup_*` cases and the cold start time).
