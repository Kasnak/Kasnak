#!/bin/sh
# One release build: Windows (this PC), Linux (Docker, build-linux.sh) and macOS (over SSH) side by
# side, then the signed update feed (updater-feed.mjs). docs/desktop.md, Releases.
# Needs TAURI_SIGNING_PRIVATE_KEY (+ TAURI_SIGNING_PRIVATE_KEY_PASSWORD) and KASNAK_MAC=user@host
# (a Mac with ~/kasnak-build/build-mac.sh and its checkout in ~/kasnak-build/Kasnak).
# Usage, from anywhere in the repository: sh apps/desktop/scripts/release.sh [target dir]
set -eu
root=$(git rev-parse --show-toplevel) # D:/… on Windows: cargo and node get a path they understand
cd "$root"
: "${TAURI_SIGNING_PRIVATE_KEY:?set the update signing key}"
: "${KASNAK_MAC:?set KASNAK_MAC=user@host}"
target=${1:-target-desktop-final}
# Absolute: pnpm runs tauri in apps/desktop, where a relative CARGO_TARGET_DIR means a fresh, cold build.
case $target in /* | ?:*) ;; *) target=$root/$target ;; esac
bundle=$target/release/bundle
logs=$target/release-logs
mkdir -p "$logs" "$bundle/macos" "$bundle/linux"
version=$(node -p "require('./apps/desktop/src-tauri/tauri.conf.json').version")
start=$(date +%s)

windows() {
  CARGO_TARGET_DIR=$target CARGO_BUILD_JOBS=${KASNAK_WINDOWS_JOBS:-6} pnpm --filter @kasnak/desktop tauri build
}

linux() {
  sh apps/desktop/scripts/build-linux.sh "$bundle/linux"
}

mac() {
  git bundle create "$logs/kasnak.bundle" HEAD
  scp -q -o BatchMode=yes "$logs/kasnak.bundle" "$KASNAK_MAC:kasnak-build/kasnak.bundle"
  # Stale dmg mounts make the dmg step fail with "Resource busy": detach them first.
  ssh -o BatchMode=yes "$KASNAK_MAC" "set -e
    for d in \$(hdiutil info | awk '/kasnak-build/{f=1} f&&/^\/dev\/disk[0-9]+\t/{print \$1; f=0}'); do hdiutil detach \$d -force >/dev/null 2>&1 || true; done
    cd ~/kasnak-build/Kasnak
    git fetch -q ../kasnak.bundle HEAD:refs/remotes/bundle/main
    git checkout -q -B main refs/remotes/bundle/main
    ~/kasnak-build/build-mac.sh
    cd ~/kasnak-build/target/release/bundle/macos
    COPYFILE_DISABLE=1 tar -czf Kasnak_${version}_aarch64.app.tar.gz Kasnak.app"
  scp -q -o BatchMode=yes "$KASNAK_MAC:kasnak-build/target/release/bundle/dmg/Kasnak_${version}_aarch64.dmg" \
    "$KASNAK_MAC:kasnak-build/target/release/bundle/macos/Kasnak_${version}_aarch64.app.tar.gz" "$bundle/macos/"
}

windows > "$logs/windows.log" 2>&1 & win=$!
linux > "$logs/linux.log" 2>&1 & lin=$!
mac > "$logs/mac.log" 2>&1 & mc=$!
failed=
wait $win || failed="$failed windows"
wait $lin || failed="$failed linux"
wait $mc || failed="$failed mac"
echo "builds took $(( ($(date +%s) - start) / 60 )) min"
if [ -n "$failed" ]; then
  echo "FAILED:$failed (logs in $logs)" >&2
  exit 1
fi
node apps/desktop/scripts/updater-feed.mjs "$target"
