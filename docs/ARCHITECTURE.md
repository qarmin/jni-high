# Architecture

## Crates

- `jni-high`: `AndroidContext` (JavaVM plus the `AndroidApp`, set once with `init`), the `android::*` helper modules, `BridgeError`, `dex` (class loading from embedded bytes) and `storage` (host-testable path helper). Only the `android` tree is compiled for `target_os = "android"`.
- `jni-high-macros`: `android_bridge!` generates typed static calls to Java classes and `callback fn` natives registered with `RegisterNatives`.
- `jni-high-build`: `compile_dex(source_dir, out)` for `build.rs`: `javac --release 8`, then `d8 --min-api 26`, found through `ANDROID_HOME` or `ANDROID_SDK_ROOT` and `JAVA_HOME` or `PATH`.

## Data flow of a helper call

A helper fetches `AndroidContext::current()`, attaches the thread to the VM, calls the Android API through jni and maps Java exceptions to `BridgeError::JavaException` (the exception is cleared).

## Activity result bridge

A `NativeActivity` app has no Java class of its own, so nothing receives `onActivityResult` or `onRequestPermissionsResult`. `android::activity_result` loads `dex/jni_high.dex` (built from `java/io/github/jni_high/ResultFragment.java`) with `InMemoryDexClassLoader` and attaches a view-less `android.app.Fragment` to the activity. The fragment starts the intent or permission dialog, receives the answer and calls a `static native` method; the Rust side matches the answer to the pending request by request code (`PENDING` map) and completes it. The fragment removes itself after the answer. Rust-side parsing of the answers (`parse_answers`) and `storage::tree_uri_path` are unit tested on the host.

## Text input

`android::text_input` loads the same dex (`jni_high.dex`) and uses `java/io/github/jni_high/TextInput.java`: a one pixel view with an `InputConnection` takes the focus while the app edits text. The keyboard's operations (`commitText`, `setComposingText`, `setComposingRegion`, `deleteSurroundingText`, `sendKeyEvent`, `performEditorAction`, `setSelection`) go to Rust as `Event`s on the Java main thread; the app answers with `update(State)`. The view keeps its own `Editable` so the keyboard can read the text around the caret, and `update` is applied only when the app has processed as many events as Java sent (`processed`), so a state that is behind never overwrites text just typed.
