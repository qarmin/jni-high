#!/usr/bin/env bash
# The automatic device test: builds and installs examples/probe, then runs its suite (examples/probe/src/suite.rs) once per phase and prints one PASS/FAIL line per case. Exits non-zero when a case fails or a phase times out.
#   scripts/android_device_test.sh                     phases denied and granted, no person needed
#   scripts/android_device_test.sh --interactive       also the phase that waits for taps (permission dialog, file and directory choosers); NEEDS lines say what to do
#   scripts/android_device_test.sh --emulator          boot the emulator first when no device is running
#   scripts/android_device_test.sh --large-mb 400      size of the file the large share case copies (default 400, 0 skips it; the Java heap is 256 MB)
#   scripts/android_device_test.sh --skip-build        reuse the installed probe
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${root}"
package="io.github.jni_high.probe"
phase_timeout=420
large_mb=400
interactive=no
build=yes
probe_args=()
while (($#)); do
    case "$1" in
        --interactive) interactive=yes ;;
        --emulator) probe_args+=(--emulator) ;;
        --large-mb) large_mb="$2"; shift ;;
        --skip-build) build=no ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
    shift
done

mkdir -p tmp/logs
log_dir="tmp/logs/device_test"
mkdir -p "${log_dir}"

if [[ "${build}" == yes ]]; then
    scripts/android_probe.sh --no-start "${probe_args[@]}"
fi

# Dismisses what the cases open (share sheets) so the next case is not covered by them; BACK on the probe itself would close it.
dismiss_loop() {
    while sleep 3; do
        if ! adb shell dumpsys window 2>/dev/null | grep -m1 mCurrentFocus | grep -q "${package}"; then
            adb shell input keyevent KEYCODE_BACK >/dev/null 2>&1 || true
        fi
    done
}

run_phase() {
    local name="$1" notifications="$2" with_people="$3"
    local log="${log_dir}/${name}.log"
    echo "=== phase ${name}: notifications ${notifications}, interactive ${with_people}"
    adb shell am force-stop "${package}"
    if [[ "${notifications}" == granted ]]; then
        adb shell pm grant "${package}" android.permission.POST_NOTIFICATIONS 2>/dev/null || true
        adb shell appops set "${package}" MANAGE_EXTERNAL_STORAGE allow 2>/dev/null || true
    else
        adb shell pm revoke "${package}" android.permission.POST_NOTIFICATIONS 2>/dev/null || true
        adb shell appops set "${package}" MANAGE_EXTERNAL_STORAGE deny 2>/dev/null || true
    fi
    adb shell "run-as ${package} sh -c 'mkdir -p files && printf \"suite\nnotifications=${notifications}\nlarge_mb=${large_mb}\ninteractive=${with_people}\n\" > files/step'"
    adb logcat -c
    adb shell input keyevent KEYCODE_WAKEUP
    adb shell wm dismiss-keyguard >/dev/null 2>&1 || true
    adb shell am start -n "${package}/android.app.NativeActivity" >/dev/null
    local dismiss_pid=""
    if [[ "${with_people}" == no ]]; then
        dismiss_loop & dismiss_pid=$!
    fi
    : >"${log}"
    local started now seen=0
    started="$(date +%s)"
    while true; do
        sleep 2
        adb logcat -d -s probe | perl -ne 'print "$1\n" if /^\S+\s+\S+\s+\d+\s+\d+\s+\w\s+probe\s*: (?:[\w:]+: )?(.*)$/' >"${log}"
        if (($(grep -c '^NEEDS' "${log}") > seen)); then
            grep '^NEEDS' "${log}" | tail -n +"$((seen + 1))" | sed 's/^NEEDS/>>> YOU: /'
            seen="$(grep -c '^NEEDS' "${log}")"
        fi
        grep -q '^SUITE_DONE' "${log}" && break
        now="$(date +%s)"
        if ((now - started > phase_timeout)); then
            echo "TIMEOUT: no SUITE_DONE in ${phase_timeout} s (the probe may have crashed, see ${log})" >&2
            [[ -n "${dismiss_pid}" ]] && kill "${dismiss_pid}" 2>/dev/null || true
            return 1
        fi
    done
    [[ -n "${dismiss_pid}" ]] && kill "${dismiss_pid}" 2>/dev/null || true
    grep '^CASE' "${log}" | sed 's/^CASE /  /'
    grep '^SUITE_DONE' "${log}"
    ! grep -q '^CASE .* FAIL' "${log}"
}

cleanup() { adb shell "rm -f /sdcard/Download/jni_high_large*.bin /sdcard/Download/suite_small*.txt" >/dev/null 2>&1 || true; }
trap cleanup EXIT

status=0
run_phase denied denied no || status=1
run_phase granted granted no || status=1
if [[ "${interactive}" == yes ]]; then
    run_phase interactive granted yes || status=1
fi
((status == 0)) && echo "ALL PHASES PASSED" || echo "SOME CASES FAILED, logs in ${log_dir}"
exit "${status}"
