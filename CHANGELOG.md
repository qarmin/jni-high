# Changelog

## Version 0.2.0 - 22.12.2026r

### Core
- BREAKING: `AndroidContext::init` returns `BridgeResult<()>` and fails with `VmNotAvailable` instead of panicking on a null JVM pointer
- BREAKING: `BridgeError` is built with `thiserror`, has new variants (`UnsupportedSdk`, `Unavailable`, `NoAnswer`, `Read`) and `Io` converts with `From`
- BREAKING: `AndroidContext::load_dex` takes `&'static [u8]` and the free `dex::load_dex` has a new signature
- Activity result bridge: a view-less fragment in a runtime-loaded dex delivers results of choosers and dialogs (https://github.com/qarmin/jni-high/pull/1)
- `permissions`: request and check runtime permissions, including notifications
- `share`: share text and files, files are copied in chunks with one Java array
- `documents`: file picker and document choosers
- `text_input`: input method connection for `NativeActivity` (kinds of fields, sentence capitals, hiding the keyboard)
- `system_bars` and `insets`: light and dark bars, window insets
- `device::font_scale`: the user's font size setting
- `vibration`, `notifications`, `clipboard`, `browser`, `connectivity` and `locale` extended and reworked
- `storage::tree_uri_path`, `files_dir` and `cache_dir`
- `AndroidContext::current`, `attach_on_main_thread` and `post_on_main_thread`
- Crates.io metadata (readme, keywords, categories)

### Macros
- `android_bridge!`: the generated code refers to jni only through `jni_high::__private`

### Build
- `compile_dex` really compiles Java with `javac` and `d8` from the Android SDK
