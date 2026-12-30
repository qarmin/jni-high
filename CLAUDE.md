# jni-high

High-level Rust <-> Android/Java bridge on top of jni-rs (MIT OR Apache-2.0). Workspace: `jni-high` (runtime, built-in helpers), `jni-high-macros` (`android_bridge!`), `jni-high-build` (`compile_dex`: javac + d8 from the Android SDK). Toolkit-agnostic: no dependency on any GUI framework. `README.md` has the usage and the module list.

## Where things are

- `docs/DECISIONS.md` design decisions with one-line reasons, deliberate limits; start here.
- `docs/ARCHITECTURE.md` crates, data flow, the activity result bridge (runtime-loaded dex with a view-less fragment).
- `docs/TODO.md` open work and the "Verify" list of code that was never run on a device.
- `docs/EXTERNAL_DEPS.md` bugs and pitfalls in cargo-apk, android-activity, jni and the Android SDK, with workarounds.
- `docs/BEST_PRACTICES.md` how to use the library: init, errors, the macro, dex classes, permissions.

## Rules

- `just lint` before a commit (formats), `just fix-noformat` in the edit loop, `just test` for host tests. `just probe` runs `examples/probe` on an emulator or device and `just device-test` runs its automatic suite (`examples/probe/src/suite.rs`, one PASS/FAIL line per case, phases with the notification permission revoked and granted, `--interactive` adds the dialogs and choosers, tapped automatically by `scripts/android_auto_tap.py`, `--manual` for a person); together they are the only check of real Android behaviour, and every new helper gets a case in the suite; `just dex` rebuilds the committed `crates/jni-high/dex/jni_high.dex` from `java/` (needs JDK and the SDK).
- Java, not Kotlin, for bridge classes: no extra runtime and a single `javac` + `d8` step.
- Errors are `BridgeError`, never panics; `unwrap` only in tests. Android-only code must pass `cargo clippy --target aarch64-linux-android` (needs the NDK in `PATH` for cc build scripts).
- Packaging (manifest, signing) stays with cargo-apk. A helper that needs a manifest component is a `jni-high-build` `Component` (Java and a manifest fragment travel with that crate, the Rust side uses `dex = app`) and its applications package with `jni-high-apk`; every other helper must keep working with plain cargo-apk.
- Files up to 500 lines. Only the plain hyphen, no hard-wrapped prose. CHANGELOG entries are written by the maintainer before a release, never while working.
