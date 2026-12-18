#!/usr/bin/env bash
# Runs one step of the probe (installed by scripts/android_probe.sh) and prints its log until `probe: done`:
#   scripts/android_probe_step.sh multi|allfiles|notify|buzz|bars|directory|share   (no argument: the basic checks)
set -euo pipefail
package="io.github.jni_high.probe"
step="${1:-}"
adb shell am force-stop "${package}"
adb shell "run-as ${package} sh -c 'mkdir -p files && echo ${step} > files/step'"
adb logcat -c
adb shell input keyevent KEYCODE_WAKEUP
adb shell am start -n "${package}/android.app.NativeActivity" >/dev/null
show() { adb logcat -d -s probe | sed -n 's/^.*probe *: //p'; }
for _ in $(seq 1 90); do
    sleep 2
    show | grep -qx "done" && break
done
show
