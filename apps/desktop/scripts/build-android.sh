#!/bin/sh
# The signed Android release: Kasnak_<version>_android.apk for the releases page and .aab for Google Play. docs/mobile.md, "A release".
# Needs ANDROID_HOME, NDK_HOME, JAVA_HOME and the key (KASNAK_ANDROID_KEY=<its properties file>).
# Usage, from anywhere in the repository: sh apps/desktop/scripts/build-android.sh [target dir]
set -eu
root=$(git rev-parse --show-toplevel) # D:/… on Windows: cargo and Gradle get a path they understand
cd "$root"
# Not shared with another checkout: Tauri writes part of the Android project only into the first one that builds.
target=${1:-target-android}
case $target in /* | ?:*) ;; *) target=$root/$target ;; esac
export CARGO_TARGET_DIR="$target"
# Gradle would keep its settings, the password among them, in the project folder.
export GRADLE_OPTS="${GRADLE_OPTS:-} -Dorg.gradle.configuration-cache=false"
version=$(node -p "require('./apps/desktop/src-tauri/tauri.conf.json').version")
built=apps/desktop/src-tauri/gen/android/app/build/outputs
out=$target/release/bundle/android
rm -rf "$built"
mkdir -p "$out"
# Play sends each device its own part: x86_64 is for Chromebooks. The file to download is for phones and tablets.
pnpm --filter @kasnak/desktop tauri android build --ci --aab --target aarch64 x86_64
pnpm --filter @kasnak/desktop tauri android build --ci --apk --target aarch64
cp "$built/bundle/universalRelease/app-universal-release.aab" "$out/Kasnak_${version}_android.aab"
cp "$built/apk/universal/release/app-universal-release.apk" "$out/Kasnak_${version}_android.apk"
ls -l "$out"
