#!/usr/bin/env bash
# Compiles the Java sources of crates/jni-high/java into crates/jni-high/dex/result_fragment.dex.
# Needs javac and the Android SDK (ANDROID_HOME): its d8 and android.jar. The dex is committed, so a normal build needs none of them.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
sdk="${ANDROID_HOME:?ANDROID_HOME is not set}"
d8="$(find "${sdk}"/build-tools -name d8 -type f | sort -V | tail -n 1)"
android_jar="$(find "${sdk}"/platforms -name android.jar | sort -V | tail -n 1)"
work="${root}/tmp/android_dex"

rm -rf "${work}"
mkdir -p "${work}/classes"
javac --release 8 -Xlint:-options -cp "${android_jar}" -d "${work}/classes" "${root}"/crates/jni-high/java/io/github/jni_high/*.java
"${d8}" --min-api 26 --lib "${android_jar}" --output "${work}" "${work}"/classes/io/github/jni_high/*.class
cp "${work}/classes.dex" "${root}/crates/jni-high/dex/result_fragment.dex"
echo "built $(wc -c <"${root}/crates/jni-high/dex/result_fragment.dex") bytes: crates/jni-high/dex/result_fragment.dex"
