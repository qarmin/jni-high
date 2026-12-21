#!/usr/bin/env bash
# The automatic device test: builds and installs examples/probe, then runs its suite (examples/probe/src/suite.rs) once per phase and prints one PASS/FAIL line per case. Exits non-zero when a case fails or a phase times out.
#   scripts/android_device_test.sh                     phases denied and granted, no person needed
#   scripts/android_device_test.sh --interactive       also the phase with the permission dialog and the file and directory choosers; scripts/android_auto_tap.py taps them, no person needed
#   scripts/android_device_test.sh --only-interactive  just that phase (no build skip: add --skip-build)
#   scripts/android_device_test.sh --manual            phase denied, then one series of real dialogs for a person (notifications, all files access, file and directory chooser; NEEDS lines say what to tap), then a phase that keeps what the person granted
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
auto_tap=yes
manual_dialogs=no
startup_limit_ms=3000
build=yes
only_interactive=no
pick_dirs=(Download DCIM Documents Pictures)
probe_args=()
while (($#)); do
    case "$1" in
        --interactive) interactive=yes ;;
        --manual) interactive=yes; auto_tap=no; manual_dialogs=yes ;;
        --emulator) probe_args+=(--emulator) ;;
        --large-mb) large_mb="$2"; shift ;;
        --skip-build) build=no ;;
        --only-interactive) interactive=yes; only_interactive=yes ;;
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
    local name="$1" notifications="$2" with_people="$3" keep="${4:-no}"
    local log="${log_dir}/${name}.log"
    echo "=== phase ${name}: notifications ${notifications}, interactive ${with_people}"
    adb shell am force-stop "${package}"
    if [[ "${keep}" == keep ]]; then
        :
    elif [[ "${notifications}" == granted ]]; then
        adb shell pm grant "${package}" android.permission.POST_NOTIFICATIONS 2>/dev/null || true
        adb shell appops set "${package}" MANAGE_EXTERNAL_STORAGE allow 2>/dev/null || true
    else
        adb shell pm revoke "${package}" android.permission.POST_NOTIFICATIONS 2>/dev/null || true
        adb shell appops set "${package}" MANAGE_EXTERNAL_STORAGE deny 2>/dev/null || true
    fi
    adb shell "run-as ${package} sh -c 'mkdir -p files && printf \"suite\nnotifications=${notifications}\nlarge_mb=${large_mb}\ninteractive=${with_people}\nmanual=${manual_dialogs}\n\" > files/step'"
    adb logcat -c
    adb shell input keyevent KEYCODE_WAKEUP
    adb shell wm dismiss-keyguard >/dev/null 2>&1 || true
    adb shell input keyevent KEYCODE_HOME
    # -S stops a probe that is still alive (a chooser of the last phase keeps its task) so the intent never lands in an old instance.
    adb shell am start -S -n "${package}/android.app.NativeActivity" >/dev/null
    local dismiss_pid=""
    if [[ "${with_people}" == yes ]]; then
        for dir in "${pick_dirs[@]}"; do
            adb shell "mkdir -p /sdcard/${dir} && echo 'picked by the jni-high suite' > /sdcard/${dir}/suite_pick.txt"
        done
    fi
    if [[ "${with_people}" == no ]]; then
        dismiss_loop & dismiss_pid=$!
    elif [[ "${auto_tap}" == no ]]; then
        python3 -I scripts/android_auto_tap.py --back-only --seconds "${phase_timeout}" & dismiss_pid=$!
    else
        python3 -I scripts/android_auto_tap.py --seconds "${phase_timeout}" & dismiss_pid=$!
    fi
    : >"${log}"
    local started now seen=0
    started="$(date +%s)"
    while true; do
        sleep 2
        adb logcat -d -s probe | perl -ne 'print "$1\n" if /^\S+\s+\S+\s+\d+\s+\d+\s+\w\s+probe\s*: (?:[\w:]+: )?(.*)$/' >"${log}"
        if (($(grep -c '^NEEDS' "${log}") > seen)); then
            if [[ "${auto_tap}" == yes ]]; then
                grep '^NEEDS' "${log}" | tail -n +"$((seen + 1))" | sed 's/^NEEDS/    (auto tap) /'
            else
                grep '^NEEDS' "${log}" | tail -n +"$((seen + 1))" | sed 's/^NEEDS/>>> YOU: /'
            fi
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

cleanup() { adb shell "rm -f /sdcard/Download/jni_high_large*.bin /sdcard/Download/suite_small*.txt /sdcard/*/suite_pick.txt" >/dev/null 2>&1 || true; }
trap cleanup EXIT

# The activity must be on screen quickly: a call that waits for the main thread at startup stalls it for seconds (`am start -W` TotalTime).
cold_start() {
    adb shell am force-stop "${package}"
    sleep 2
    local out total state
    out="$(adb shell am start -W -n "${package}/android.app.NativeActivity" | tr -d '\r')"
    total="$(sed -n 's/^TotalTime: *//p' <<<"${out}")"
    state="$(sed -n 's/^LaunchState: *//p' <<<"${out}")"
    adb shell am force-stop "${package}"
    if [[ "${state}" == COLD && -n "${total}" ]] && ((total < startup_limit_ms)); then
        echo "  cold_start_total_time PASS ${total} ms (limit ${startup_limit_ms})"
    else
        echo "  cold_start_total_time FAIL ${total:-no value} ms, ${state:-no launch state} (limit ${startup_limit_ms})"
        return 1
    fi
}

status=0
if [[ "${only_interactive}" == no ]]; then
    cold_start || status=1
    run_phase denied denied no || status=1
    run_phase granted granted no || status=1
fi
if [[ "${interactive}" == yes ]]; then
    run_phase interactive denied yes || status=1
    if [[ "${manual_dialogs}" == yes ]]; then
        run_phase after_dialogs granted no keep || status=1
    fi
fi
((status == 0)) && echo "ALL PHASES PASSED" || echo "SOME CASES FAILED, logs in ${log_dir}"
exit "${status}"
