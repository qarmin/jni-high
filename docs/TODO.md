# TODO

## Features

- A generic start-for-result with extras; only the version that takes an action string exists, and the macro cannot express an `Intent` builder.
- `FileProvider` based sharing needs a manifest entry, so it is not possible with cargo-apk alone.
- Cargo features to switch off helper modules.
- A fragment dropped when the process dies while a chooser is open (the system restores it by class name and the app's class loader does not know it).

## Verify

- `dex` fallback to `DexClassLoader` on Android below 8: never run.
- The `game-activity` feature and Android below API 35: not run. The checks so far are an API 35 emulator and a moto g15 power (API 35) through `just probe` and `scripts/android_probe_step.sh <step>`.
- A vibration needs the system's master switch `Settings.System.vibrate_on` on (a moto g15 power ships it off and drops every vibration of an app as `ignored_for_settings`; `vibration::debug_info` reports it); mention it in the README of the module.
