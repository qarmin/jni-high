# Architecture

## Crates

- `jni-high`: `AndroidContext` (JavaVM plus the `AndroidApp`, set once with `init`), the `android::*` helper modules, `BridgeError`, `dex` (class loading from embedded bytes) and `storage` (host-testable path helper). Only the `android` tree is compiled for `target_os = "android"`.
- `jni-high-macros`: `android_bridge!` generates typed static calls to Java classes and `callback fn` natives registered with `RegisterNatives`.
- `jni-high-build`: `compile_dex(source_dir, out)` for `build.rs`: `javac --release 8`, then `d8 --min-api 26`, found through `ANDROID_HOME` or `ANDROID_SDK_ROOT` and `JAVA_HOME` or `PATH`.

## Data flow of a helper call

A helper fetches `AndroidContext::current()`, attaches the thread to the VM, calls the Android API through jni and maps Java exceptions to `BridgeError::JavaException` (the exception is cleared).

## Activity result bridge

A `NativeActivity` app has no Java class of its own, so nothing receives `onActivityResult` or `onRequestPermissionsResult`. `android::activity_result` loads `dex/jni_high.dex` (built from `java/io/github/jni_high/ResultFragment.java`) with `InMemoryDexClassLoader` and attaches a view-less `android.app.Fragment` to the activity. The fragment starts the intent or permission dialog, receives the answer and calls a `static native` method; the Rust side matches the answer to the pending request by request code (`PENDING` map) and completes it. The fragment removes itself after the answer. Rust-side parsing of the answers (`parse_answers`) and `storage::tree_uri_path` are unit tested on the host.

## Media service and packaging

`android::media` is the one helper that needs a manifest component: `io.github.jni_high.media.MediaService` (Java source in `crates/jni-high-build/components/media/`) is a foreground service of type `mediaPlayback` that owns a `MediaSession`, the media style notification with previous, play or pause and next, the audio focus request and a receiver of "becoming noisy". The player stays in Rust; `media::update(&NowPlaying)` sends the title, artist, album, state and position, `media::events()` returns the channel of `playback::Event`s (the transport buttons of the notification, the lock screen and Bluetooth, `SeekTo`, `FocusLost(Permanent | Transient | CanDuck)`, `FocusGained`, `BecomingNoisy`), `media::set_artwork` takes an image file. `playback` has no Android types and is unit tested on the host; the Java side sends integer codes (`Event::from_code`).

The class is in the application's `classes.dex`, so `jni-high-build` builds the APK: `component::Component` gives the Java and `manifest_fragment()`, `manifest::merge` adds the permissions and the `<service>` to the application's manifest (once, by tag and `android:name`), `package::build_apk` runs `aapt2 link`, adds the dex files and the libraries (stored, for `extractNativeLibs=false`), `zipalign -p` and `apksigner` with a debug key. `jni-high-apk` is the command line over them. The Rust side uses `android_bridge!` with `dex = app`: the loader is the activity's, the natives are registered with `RegisterNatives` as for a runtime dex.

## Text input

`android::text_input` loads the same dex (`jni_high.dex`) and uses `java/io/github/jni_high/TextInput.java`: a one pixel view with an `InputConnection` takes the focus while the app edits text. The keyboard's operations (`commitText`, `setComposingText`, `setComposingRegion`, `deleteSurroundingText`, `sendKeyEvent`, `performEditorAction`, `setSelection`) go to Rust as `Event`s on the Java main thread; the app answers with `update(State)`. The view keeps its own `Editable` so the keyboard can read the text around the caret, and `update` is applied only when the app has processed as many events as Java sent (`processed`), so a state that is behind never overwrites text just typed.
