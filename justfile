set export
set shell := ["bash", "-euo", "pipefail", "-c"]

adb := "adb"
demo_package := "io.github.jni_high.demo"
demo_activity := "android.app.NativeActivity"
demo_apk := "examples/demo/target/debug/apk/jni_high_demo.apk"
demo_apk_rel := "examples/demo/target/release/apk/jni_high_demo.apk"
android_target := "aarch64-linux-android"

# The SDK and the newest NDK are found by themselves (the directory that zelazo's tools/android_setup.sh fills); set ANDROID_HOME or ANDROID_NDK_HOME to use others.
export ANDROID_HOME := env("ANDROID_HOME", home_directory() / ".android-sdk")
export ANDROID_SDK_ROOT := ANDROID_HOME
export ANDROID_NDK_HOME := env("ANDROID_NDK_HOME", shell("ls -d \"$1\"/ndk/*/ 2>/dev/null | sort -V | tail -n 1 | sed 's:/$::'", ANDROID_HOME))
export PATH := ANDROID_HOME / "platform-tools" + ":" + env("PATH")

# Long recipes run through it, so their duration lands in tmp/logs/timings.tsv.
timed := justfile_directory() / "scripts/timed.sh"

default:
    @just --list

## fix
# `fix` formats and autofixes, the last step before a commit. `fix-noformat` is for the edit loop: no formatter, so lines already read stay where they are. `lint` only checks, exactly like CI.

# nightly fmt + clippy --fix + nightly fmt + stable fmt
[group('fix')]
fix:
    "{{ timed }}" fix "{{ just_executable() }}" _fix

# clippy --fix without any formatter
[group('fix')]
fix-noformat:
    cargo clippy --workspace --fix --allow-dirty --allow-staged --all-features --all-targets
    cargo clippy --fix --allow-dirty --allow-staged --target {{ android_target }} -p jni-high --features native-activity

# stable fmt check + clippy with warnings as errors on the host and the Android target, changes nothing
[group('fix')]
lint:
    "{{ timed }}" lint "{{ just_executable() }}" _lint

[private]
_fix:
    cargo +nightly fmt --all
    cargo clippy --workspace --fix --allow-dirty --allow-staged --all-features --all-targets
    cargo clippy --fix --allow-dirty --allow-staged --target {{ android_target }} -p jni-high --features native-activity
    cargo +nightly fmt --all
    # Stable has the last word; it warns about the nightly-only options of .rustfmt.toml, harmless noise.
    cargo fmt --all 2>/dev/null

[private]
_lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    cargo clippy --target {{ android_target }} -p jni-high --features native-activity -- -D warnings
    cargo clippy --manifest-path examples/probe/Cargo.toml --target {{ android_target }} -- -D warnings

# cargo check of the library crates on the host (the Android modules are cfg-gated, see check-android)
[group('fix')]
check:
    cargo check --workspace

# cargo check of the library for the Android target (no NDK needed)
[group('fix')]
check-android:
    cargo check --target {{ android_target }} -p jni-high --features native-activity

## test

# unit tests of the host-testable logic (the Android calls need a device: see `probe`)
[group('test')]
test *args:
    "{{ timed }}" test cargo test --workspace --all-features --all-targets {{ args }}

# builds examples/probe, installs it on a device or a headless emulator and starts it; follow with `adb logcat -s probe`
[group('test')]
probe *args:
    scripts/android_probe.sh {{ args }}

# the automatic suite of examples/probe on a device or the emulator, phases without and with the notification permission; `--interactive` adds the cases that need taps, `--emulator` boots the AVD first
[group('test')]
device-test *args:
    "{{ timed }}" device-test scripts/android_device_test.sh {{ args }}

## run

# the demo app on the desktop (includes Slint compilation)
[group('run')]
run:
    cargo run --manifest-path examples/demo/Cargo.toml --bin jni-high-demo

# check the demo crate on the desktop
[group('run')]
check-demo:
    cargo check --manifest-path examples/demo/Cargo.toml

## android

# rebuild crates/jni-high/dex/result_fragment.dex from crates/jni-high/java (javac and the SDK's d8)
[group('android')]
dex:
    scripts/android_dex.sh

## setup

# Bumps only incompatible (major) version requirements, compatible ones are left to `cargo update` (needs cargo-edit)
[group('setup')]
upgrade:
    cargo upgrade --compatible ignore --incompatible allow
    cargo update

# read-only health check
[group('setup')]
doctor:
    #!/usr/bin/env bash
    set -uo pipefail
    fail=0
    check() {
        local name="$1"; shift
        local out
        if out="$("$@" 2>&1)"; then
            printf "  [OK]      %-32s %s\n" "${name}" "$(head -n1 <<<"${out}")"
        else
            printf "  [MISSING] %s\n" "${name}"
            fail=$((fail + 1))
        fi
    }
    check "rustc"             rustc --version
    check "nightly rustfmt"   rustup run nightly cargo fmt --version
    check "clippy"            cargo clippy --version
    check "target ${android_target}" bash -c "rustup target list --installed | grep -q ${android_target}"
    check "cargo-apk (demo, probe)"  cargo apk --help
    check "javac (just dex)"  javac -version
    check "ANDROID_HOME"      bash -c 'test -d "${ANDROID_HOME:-}"'
    ((fail == 0)) && echo "All good." || { echo "${fail} tools are missing - run 'just setup'."; exit 1; }

# installs whatever `doctor` flagged as missing (Rust-level tools only)
[group('setup')]
setup:
    #!/usr/bin/env bash
    set -euo pipefail
    rustup toolchain list | grep -q '^nightly' || rustup toolchain install nightly --profile minimal
    rustup component add rustfmt --toolchain nightly
    rustup component add clippy
    rustup target add {{ android_target }} x86_64-linux-android
    command -v cargo-apk >/dev/null 2>&1 || cargo install cargo-apk --locked
    command -v cargo-upgrade >/dev/null 2>&1 || cargo install cargo-edit --locked
    echo "Done - run 'just doctor' to verify."

# nightly toolchain pieces the ASAN demo build needs
[group('setup')]
setup_sanitizer:
    rustup install nightly
    rustup component add rust-src --toolchain nightly-x86_64-unknown-linux-gnu
    rustup component add llvm-tools-preview --toolchain nightly-x86_64-unknown-linux-gnu

## demo

# Debug build + install + launch on connected Android device
[group('android')]
demo:
    #!/usr/bin/env bash
    set -euo pipefail
    cd examples/demo
    cargo apk build --lib
    cd ../..
    {{adb}} install -r {{demo_apk}}
    {{adb}} shell am start -n {{demo_package}}/{{demo_activity}}
    {{adb}} logcat -v time "jni-high-demo:V" "RustStdoutStderr:V" "*:S"

# Release build + install + launch
[group('android')]
demor:
    #!/usr/bin/env bash
    set -euo pipefail
    cd examples/demo
    cargo apk build --lib --release
    cd ../..
    {{adb}} install -r {{demo_apk_rel}}
    {{adb}} shell am start -n {{demo_package}}/{{demo_activity}}

# Logcat for the normal demo (app logs only)
[group('android')]
log:
    {{adb}} logcat -v time "jni-high-demo:V" "RustStdoutStderr:V" "*:S"

# Logcat for the ASAN demo build - includes crash daemon, ASAN reports, app logs.
# Run this in a separate terminal while the app is running.
[group('android')]
log_asan:
    {{adb}} logcat -v time "jni-high-demo:V" "RustStdoutStderr:V" "DEBUG:V" "libc:V" "crash_dump:V" "tombstoned:V" "ActivityManager:I" "*:S"

# Build, install, and launch a debug APK instrumented with AddressSanitizer.
#
# ASAN is injected via wrap.sh + LD_PRELOAD - the only supported injection method
# on Android. Requires extractNativeLibs=true (set in Cargo.toml so cargo-apk
# emits it) and a debuggable build so Android honours wrap.sh.
#
# Pass `smoke` to trigger a deliberate heap-buffer-overflow at startup to
# verify ASan is active before running real code:
#   just demo_asan smoke
#
# Needs the SDK and NDK (found under ~/.android-sdk by default, see the top of this file) and a debug keystore at ~/.android/debug.keystore.
[group('android')]
demo_asan smoke="":
    #!/usr/bin/env bash
    set -euo pipefail
    : "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to your NDK root (e.g. \$ANDROID_HOME/ndk/26.3.11579264)}"
    : "${ANDROID_HOME:?Set ANDROID_HOME to your Android SDK root}"
    ROOT="$(pwd)"
    TRIPLE=aarch64-linux-android
    API=23
    ABI=arm64-v8a

    HOSTTAG=$(ls "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" | head -n1)
    TOOLBIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$HOSTTAG/bin"

    # 1. Build the standard APK. Cargo.toml sets extract_native_libs=true so
    #    cargo-apk emits android:extractNativeLibs="true" in the manifest.
    #    That attribute lets Android extract libs to disk so wrap.sh can run.
    cd examples/demo && cargo apk build --lib && cd "$ROOT"
    APK="$ROOT/{{demo_apk}}"

    # 2. Locate the ASAN runtime shipped with the NDK.
    ASAN_RT=$(find "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$HOSTTAG/lib/clang" \
        -name "libclang_rt.asan-aarch64-android.so" | head -n1)
    [ -n "$ASAN_RT" ] || { echo "ASan runtime not found in NDK at $ANDROID_NDK_HOME"; exit 1; }

    # 3. Rebuild the .so with ASan instrumentation via nightly.
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLBIN/${TRIPLE}${API}-clang"
    export CC_aarch64_linux_android="$TOOLBIN/${TRIPLE}${API}-clang"
    export AR_aarch64_linux_android="$TOOLBIN/llvm-ar"
    export RUSTFLAGS="-Zsanitizer=address -Cforce-frame-pointers=yes -Cdebuginfo=2"
    cargo +nightly build --manifest-path examples/demo/Cargo.toml --target "$TRIPLE" --lib
    ASAN_SO="$ROOT/examples/demo/target/$TRIPLE/debug/libjni_high_demo.so"

    # 4. Stage instrumented .so, ASAN runtime, and wrap.sh into a temp tree;
    #    inject all three into the APK under lib/arm64-v8a/.
    TMP=$(mktemp -d)
    trap "rm -rf '$TMP'" EXIT
    mkdir -p "$TMP/lib/$ABI"

    cp "$ASAN_SO" "$TMP/lib/$ABI/"
    cp "$ASAN_RT" "$TMP/lib/$ABI/"
    cp examples/demo/asan_wrap.sh "$TMP/lib/$ABI/wrap.sh"

    cd "$TMP" && zip -r "$APK" lib/ && cd "$ROOT"

    # 5. Re-sign the modified APK with the debug keystore.
    APKSIGNER=$(find "$ANDROID_HOME/build-tools" -name "apksigner" | sort -V | tail -1)
    [ -n "$APKSIGNER" ] || { echo "apksigner not found in $ANDROID_HOME/build-tools"; exit 1; }
    "$APKSIGNER" sign --ks ~/.android/debug.keystore --ks-pass pass:android --key-pass pass:android "$APK"

    # 5b. Ensure extractNativeLibs=true is in the manifest (required for wrap.sh).
    #     cargo-apk should emit it from Cargo.toml; patcher is a safety net if not.
    python3 examples/demo/patch_manifest.py "$APK"

    # 6. Install, optionally arm the smoke test, clear logcat, launch.
    # --no-incremental: Incremental Install streams libs on-demand so they are
    # never extracted to disk; wrap.sh would never execute and ASAN can't load.
    {{adb}} install --no-incremental -r "$APK"
    if [ "{{smoke}}" = "smoke" ]; then
        {{adb}} shell "touch /data/local/tmp/jni_high_asan_smoketest"
        echo "Smoke test enabled: app will deliberately heap-overflow at startup."
    fi
    {{adb}} logcat -c || true
    {{adb}} shell am start -n {{demo_package}}/{{demo_activity}}
    echo ""
    echo "App launched. Run 'just log_asan' in another terminal to see logs."
    echo "Or run 'just demo_symbolize' after a crash to symbolize the stack."
    # Wait a moment then dump the tombstone; the crash typically happens within seconds.
    sleep 5
    echo ""
    echo "--- tombstone (most recent crash, if any) ---"
    {{adb}} shell "ls -t /data/tombstones/ 2>/dev/null | head -1 | xargs -I{} cat /data/tombstones/{} 2>/dev/null" || true

# Symbolize the most recent tombstone from the device.
# Pass an optional path to a saved tombstone file instead.
[group('android')]
demo_symbolize file="":
    #!/usr/bin/env bash
    set -euo pipefail
    : "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to your NDK root}"
    SYM="examples/demo/target/aarch64-linux-android/debug"
    if [ -n "{{file}}" ]; then
        "$ANDROID_NDK_HOME/ndk-stack" -sym "$SYM" -dump "{{file}}"
    else
        TOMB=$({{adb}} shell "ls -t /data/tombstones/ 2>/dev/null | head -1" | tr -d '\r')
        [ -n "$TOMB" ] || { echo "No tombstones found on device"; exit 1; }
        echo "Symbolizing /data/tombstones/$TOMB ..."
        {{adb}} shell cat "/data/tombstones/$TOMB" | "$ANDROID_NDK_HOME/ndk-stack" -sym "$SYM"
    fi

## release
# `just publish`: host tests, lint, a dry run of `jni-high-macros` and `jni-high-build` and a package listing of `jni-high` (its dry run needs the macros on crates.io), then asks; only a capital Y publishes `jni-high-macros`, `jni-high` and `jni-high-build`. Fails unless the branch is master with a clean tree. Needs `cargo login`.
[group('release')]
publish:
    #!/usr/bin/env bash
    set -euo pipefail
    branch=$(git branch --show-current)
    if [ "$branch" != "master" ]; then
        echo "publish only from the master branch, this is '$branch'" >&2
        exit 1
    fi
    if [ -n "$(git status --porcelain)" ]; then
        echo "publish needs a clean working tree" >&2
        exit 1
    fi
    version=$(cargo pkgid -p jni-high | sed 's/.*[#@]//')
    just lint
    just test
    echo "== dry run: jni-high-macros $version"
    cargo publish --dry-run -p jni-high-macros
    echo "== dry run: jni-high-build $version"
    cargo publish --dry-run -p jni-high-build
    echo "== package listing: jni-high (the dex must be in it)"
    cargo package -p jni-high --list --allow-dirty | grep -E "dex|^src/lib.rs"
    read -r -p "Publish jni-high-macros, jni-high and jni-high-build $version to crates.io? Type Y to confirm: " answer
    if [ "$answer" != "Y" ]; then
        echo "Not published."
        exit 1
    fi
    cargo publish -p jni-high-macros
    cargo publish -p jni-high
    cargo publish -p jni-high-build
