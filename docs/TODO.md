# TODO

## Features

- A generic start-for-result with extras; only the version that takes an action string exists, and the macro cannot express an `Intent` builder.
- `FileProvider` based sharing needs a manifest entry, so it is not possible with cargo-apk alone.
- Cargo features to switch off helper modules.
- A fragment dropped when the process dies while a chooser is open (the system restores it by class name and the app's class loader does not know it).

## Verify

- `dex` fallback to `DexClassLoader` on Android below 8: never run.
- `just device-test --interactive` taps the permission dialog and the choosers with `scripts/android_auto_tap.py` (uiautomator, English labels and resource ids of AOSP): only the AOSP emulator was tried, other vendors' dialogs may need more rules; `--manual` leaves the taps to a person.
- The `game-activity` feature and Android below API 35: not run. The checks so far are an API 35 emulator and a moto g15 power (API 35) through `just probe` and `scripts/android_probe_step.sh <step>`.
- `android::text_input`: checked with Gboard and ADB Keyboard on an API 35 emulator only (typing, composition, suggestions, backspace into a word, emoji); not checked on a phone, with a CJK method, with the cursor swipe over the space bar (`Event::Select`), with a hardware keyboard while the view has focus, or with several fields in a row (the keyboard is not restarted when the focus moves from one field to another). There is no probe case: the probe has no text field.
