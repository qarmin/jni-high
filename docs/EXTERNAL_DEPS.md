# External dependencies

## cargo-apk

- CA-2: a `[workspace]` section with `members` in the app crate is rejected; keep an example app as its own workspace (`examples/probe` does). Status: pitfall.
- CA-3: a non-release profile is signed with the debug key unless a signing profile is configured. Status: pitfall.
- CA-4: `cargo check --target aarch64-linux-android` fails in crates with a `cc` build script unless an NDK clang is in `PATH`. Workaround: `just check-android` and the CI job set it up. Status: pitfall.

## android-activity 0.6, winit 0.30

Neither forwards `onActivityResult` or the permission answer to Rust, because `NativeActivity` cannot be subclassed from Rust. Workaround: `android::activity_result` (a runtime-loaded fragment). Status: to report (an upstream hook would remove the need for the dex).

## jni 0.22

Raw casts of local references (`from_raw`) are unsafe; the crate uses `cast_local` and the `jni_str!` and `jni_sig!` macros. Status: pitfall, not a bug.
