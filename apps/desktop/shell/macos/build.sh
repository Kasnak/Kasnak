#!/bin/sh
# Build the Kasnak Quick Look thumbnail extension (PLAN.md D-35) as a universal, signed
# build/KasnakThumbnail.appex. Tauri copies it to Kasnak.app/Contents/PlugIns
# (bundle.macOS.files in tauri.macos.conf.json); beforeBuildCommand runs this script.
#
#   sh shell/macos/build.sh                       build the .appex (no-op on non-macOS hosts)
#   sh shell/macos/build.sh --selftest a.kas …    also build and run the KasZip self test
#
# Signing: APPLE_SIGNING_IDENTITY (the same variable Tauri uses) signs with hardened runtime;
# without it the extension is signed ad hoc, which is enough for local testing only.
#
# UNVERIFIED: written on Windows; not yet run on a Mac (see docs/desktop.md).
set -eu
cd "$(dirname "$0")"

if [ "$(uname -s)" != "Darwin" ]; then
  echo "[kasnak-ql] not macOS: skipping the Quick Look extension"
  exit 0
fi

SDK="$(xcrun --sdk macosx --show-sdk-path)"
OUT=build/KasnakThumbnail.appex
rm -rf build
mkdir -p "$OUT/Contents/MacOS" build/arm64 build/x86_64

for ARCH in arm64 x86_64; do
  if [ "$ARCH" = arm64 ]; then TARGET=arm64-apple-macos11.0; else TARGET=x86_64-apple-macos10.15; fi
  xcrun swiftc -O -whole-module-optimization -parse-as-library \
    -module-name KasnakThumbnail -target "$TARGET" -sdk "$SDK" \
    -Xlinker -e -Xlinker _NSExtensionMain \
    -framework Foundation -framework CoreGraphics -framework ImageIO -framework QuickLookThumbnailing \
    -lcompression \
    Sources/KasZip.swift Sources/ThumbnailProvider.swift \
    -o "build/$ARCH/KasnakThumbnail"
done

xcrun lipo -create build/arm64/KasnakThumbnail build/x86_64/KasnakThumbnail \
  -output "$OUT/Contents/MacOS/KasnakThumbnail"
cp Info.plist "$OUT/Contents/Info.plist"
plutil -lint "$OUT/Contents/Info.plist"

if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp \
    --entitlements KasnakThumbnail.entitlements --sign "$APPLE_SIGNING_IDENTITY" "$OUT"
else
  codesign --force --entitlements KasnakThumbnail.entitlements --sign - "$OUT"
fi
codesign --verify --strict --verbose=2 "$OUT"
echo "[kasnak-ql] built $(pwd)/$OUT"

if [ "${1:-}" = "--selftest" ]; then
  shift
  xcrun swiftc -O -parse-as-library -sdk "$SDK" -framework Foundation -framework CoreGraphics -framework ImageIO -lcompression \
    Sources/KasZip.swift Tests/SelfTest.swift -o build/kasnak-ql-selftest
  ./build/kasnak-ql-selftest "$@"
fi
