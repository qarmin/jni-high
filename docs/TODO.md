# TODO

## Features

- A generic start-for-result with extras; only the version that takes an action string exists, and the macro cannot express an `Intent` builder.
- `FileProvider` based sharing needs a manifest entry, so it is not possible with cargo-apk alone.
- Cargo features to switch off helper modules.
- Vibration: on the maintainer's device (moto g15 power, API 35) every vibration of an app is dropped by the system (`ignored_for_settings`) because the master switch `Settings.System.vibrate_on` is 0 (`vibration::debug_info` reports it); the motor works (`cmd vibrator_manager synced -f oneshot 800 255`). Not yet checked: that `vibrate`, `click` and `haptic_tick` are felt with the switch on.

## Verify

- `documents::pick_files` on a device (moto g15 power, API 35): checked, one 17.6 MB file byte-exact, four files in one choice and the number added to a repeated name.

- `dex` fallback to `DexClassLoader` on Android below 8: never run.
- `permissions::request_all_files_access`: opens the settings screen; the grant was never done on a device.
- `system_bars::set_light` on a device (moto g15 power): the call succeeds on the main thread (`AndroidContext::attach_on_main_thread`), the visual effect was not looked at.
- The permission dialog and the directory chooser on a locked or sleeping device (API 35, moto g15 power): the request no longer crashes the process (`commitNowAllowingStateLoss`, Java errors answered as a failure), the permission answer and `pick_directory` (returned `/storage/emulated/0/Pictures`) and `share_file` were observed working there.
- `notifications` posting, `vibration::vibrate` and `click`, the `game-activity` feature, any physical device: not run; only an API 35 x86_64 emulator was used (`just probe`).
