# Decisions

- The crate stays toolkit-agnostic: any GUI framework (zelazo, slint, egui) builds on it, none is a dependency. Why: one Android layer for every project, without circular coupling.
- Bridge classes are Java, not Kotlin. Why: no Kotlin stdlib in the dex and one `javac` + `d8` step in `jni-high-build`.
- Extra Java is loaded at run time from a dex instead of declared in the manifest. Why: cargo-apk cannot add components, and a runtime dex works for every packaging tool.
- The result bridge needs Android 8 (API 26) because of `InMemoryDexClassLoader`; `dex` has a `DexClassLoader` fallback for older versions. Why: 8 and newer covers practically every device in use.
- Packaging stays with cargo-apk (or xbuild, Gradle) for every helper that needs no manifest component. Why: building APKs is a different problem from calling Android APIs.
- A helper that needs a manifest component (`android::media`) ships its Java and its manifest fragment in `jni-high-build` (`component::Component`), and an application with such a helper packages itself with `jni-high-apk` (merge of the fragments, d8, aapt2, zipalign, apksigner). Why: Android creates a `Service` by the class name of the manifest from the app's own `classes.dex`, which no runtime-loaded dex and no cargo-apk can provide.
- `android_bridge!` takes `dex = app` for classes of the application's own dex; natives of such a class are still registered at run time. Why: no `Java_*` exports, one mechanism for both kinds of class.
- Audio focus, the notification and the session are Java; the decisions (pause, duck, resume) are Rust's, as `Event`s. Why: the player is in Rust and only it knows what ducking means for its output.
- `AndroidContext::init` returns `BridgeResult<()>` and `load_dex` takes `&'static [u8]`. Why: no panics on the UI path, and the loader keeps the buffer for the life of the class loader.
- Errors are a `thiserror` enum (`BridgeError`), unsupported API levels give `UnsupportedSdk`, not a crash. Why: callers can degrade gracefully.
- MSRV is 1.97 (newest stable minus 3), set in `rust-version` and `clippy.toml`. Why: project baseline.
- Modules are not gated by cargo features. Why: unused modules cost nothing at runtime, and gating multiplies the CI matrix; see TODO.

## Limits

- If the system kills the process while a chooser is open, the restored activity tries to recreate the fragment of a class the app loader does not know, which crashes once at the next start. Not solvable from outside the manifest.
- `pick_directory` returns a `/storage` path that can be read only with all files access; `pick_directory_uri` returns the `content://` address for apps that use a `ContentResolver`.
