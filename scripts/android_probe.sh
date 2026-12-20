#!/usr/bin/env bash
# Builds examples/probe, installs it on the connected device or a headless emulator (AVD from AVD_NAME, default "zelazo") and starts it; the log is followed by `adb logcat -s probe`. Needs ANDROID_HOME, the NDK, cargo-apk and for the emulator /dev/kvm.
#   scripts/android_probe.sh            build, install, start
#   scripts/android_probe.sh --emulator boot the emulator first when none is running
#   scripts/android_probe.sh --no-start only build and install (used by scripts/android_device_test.sh)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${root}"
sdk="${ANDROID_HOME:?ANDROID_HOME is not set}"
ndk="$(find "${sdk}/ndk" -maxdepth 1 -mindepth 1 -type d | sort -V | tail -n 1)"
export ANDROID_NDK_HOME="${ndk}" ANDROID_SDK_ROOT="${sdk}"
package="io.github.jni_high.probe"
mkdir -p tmp/logs tmp/android

if [[ " $* " == *" --emulator "* ]] && ! adb devices | grep -q '^emulator-.*device$'; then
    setsid nohup "${sdk}/emulator/emulator" -avd "${AVD_NAME:-zelazo}" -no-window -no-audio -no-snapshot \
        -gpu swiftshader_indirect >tmp/logs/emulator.log 2>&1 &
    adb wait-for-device
fi
until [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]]; do sleep 3; done

case "$(adb shell getprop ro.product.cpu.abi | tr -d '\r')" in
    arm64-v8a) target=aarch64-linux-android ;;
    x86_64) target=x86_64-linux-android ;;
    *) echo "unsupported ABI" >&2; exit 1 ;;
esac
keystore=tmp/android/phone.keystore
if [[ ! -f "${keystore}" ]]; then
    keytool -genkeypair -keystore "${keystore}" -storepass android -keypass android -alias probe -keyalg RSA \
        -keysize 2048 -validity 10000 -dname "CN=jni-high test build" >&2
fi
(cd examples/probe && cargo apk build --lib --target "${target}" --profile dev)
apk=examples/probe/target/debug/apk/jni-high-probe.apk
adb install -r "${apk}" || { adb uninstall "${package}" >/dev/null; adb install "${apk}"; }
if [[ " $* " == *" --no-start "* ]]; then
    exit 0
fi
adb logcat -c
adb shell am start -n "${package}/android.app.NativeActivity"
echo "started; follow with: adb logcat -s probe"
