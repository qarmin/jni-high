# TODO

## Features

- Choosing a single file or several files (`ACTION_OPEN_DOCUMENT`) and reading them through a `ContentResolver` into the app's cache.
- A generic start-for-result with extras; only the version that takes an action string exists, and the macro cannot express an `Intent` builder.
- `FileProvider` based sharing needs a manifest entry, so it is not possible with cargo-apk alone.
- Cargo features to switch off helper modules.
- Vibration: the README states it does not work on the maintainer's device and the cause is not diagnosed; `vibration::haptic_tick` is the alternative.

## Verify

- `dex` fallback to `DexClassLoader` on Android below 8: never run.
- `permissions::request_all_files_access`: opens the settings screen; the grant was never done on a device.
- `system_bars::set_light` on a device: the call returns, the visual effect was not looked at.
- `notifications` posting, `vibration::vibrate` and `click`, the `game-activity` feature, any physical device: not run; only an API 35 x86_64 emulator was used (`just probe`).
