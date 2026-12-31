# Kasnak on Android, iPhone and iPad (PLAN.md D-121)

The phone and tablet apps are the desktop app's own crate (`apps/desktop/src-tauri`) built for Tauri 2's mobile
targets: the same engine, the same interface (`packages/ui`, phone layout: `docs/ui.md` "Phones and tablets"), no
limits of the web edition. What works, what is left out and why is in D-121. This file is the how.

| | Android | iPhone, iPad |
|---|---|---|
| State | built and tried in an emulator; see "Tried so far" | built and tried in the iPhone and iPad simulators; never on a real device |
| Identifier | `org.kasnak.app` | `org.kasnak.app` |
| Oldest system | Android 7 (API 24) with an up-to-date Android System WebView (Chrome 111 or newer) | 16.4 (the interface needs `color-mix()` and container queries) |
| Project | `src-tauri/gen/android` (in git, edited by hand) | `src-tauri/gen/apple` (in git, made by `tauri ios init`; `project.yml` is edited by hand) |
| Settings | `tauri.android.conf.json` over `tauri.conf.json` | `tauri.ios.conf.json`, `Info.ios.plist` over `tauri.conf.json` |

## How it is put together

- **Desktop only** (`cfg(desktop)` in `lib.rs`, a desktop target table in `Cargo.toml`): MCP, AI assistant, design
  library, updater, single instance, window state, Portrait. The front end asks `engine.platform === 'mobile'`;
  `apps/desktop/src/engine/host.ts` picks the phone host at build time (`TAURI_ENV_PLATFORM`).
- **Files** (`src/mobile.rs`): the pickers and "Open with" give an address (`content://…`, `file://…`), read through
  `tauri-plugin-fs`; on Android `FilesPlugin.kt` writes them, because through plugin-fs other apps see an empty file. An
  opened file is read once and has no place to save to, so the first Save asks; after that Save writes to the chosen
  file. iOS gives file addresses with `%20` for a space; `file_name` turns them into names. The system pickers cannot filter by `.kas` or `.dst`, so every file can be picked and the engine says when it
  cannot read one.
- **Bytes to Rust**: Android's web view hides request bodies, so `ipc.ts` sends them as base64 there.
- **Opened from another app**: `RunEvent::Opened` puts the address in the same queue as a double-clicked file on a
  computer. Android has no type for `.dst` and friends and sends them as `application/octet-stream`, so Kasnak is
  offered for any such file. On iOS `.kas` must not be declared as a kind of zip archive: the Files app would unpack a
  design instead of opening it.
- **Share…** in the export window: Android copies the files to the app's cache (`share/`) and opens the share sheet
  (`FilesPlugin.kt`, read-only FileProvider addresses). iOS uses the web view's `navigator.share`.
- **Closed by the system**: phones end apps in the background without asking. The autosave runs a few seconds after each
  change and stays until the design is saved, so the next start offers it back.
- **On-screen keyboard**: `watchKeyboard()` (`packages/ui/src/app/device.ts`) marks the page while it is open, by the height
  of the window and not by the focus: whatever comes back when a field loses the focus moves under the finger that is
  still tapping. A list with a search field opens with `openWithoutKeyboard`.
- **A real keyboard**: `host.onKeyboard` says whether one is connected, also when it comes or goes (Android: the
  configuration, `FilesPlugin.kt`; iOS: `GCKeyboard`, `src/mobile.rs`). Hints about keys show only then.
  When the on-screen keyboard covers the page on iOS, no real one is in use, whatever `GCKeyboard` says (a simulator always
  reports one).
- **Back on Android** closes the top one first, as Escape does on a computer, and leaves the app only with nothing open:
  `MainActivity.kt` asks the page with the event `kasnak-back`, `packages/ui/src/app/back.ts` answers. Something new that opens over
  the canvas must close with Escape and call `preventDefault()`, else Back leaves the app instead.
- **iPhone held sideways**: `screen.orientation` says portrait all the time there; `phoneLayout()` looks at the window.
- **Bars and keyboard**: on Android `MainActivity.kt` keeps the page clear of the status bar, a camera cutout and the
  keyboard; on iOS the style sheet does it (`env(safe-area-inset-*)`).

## Android

Needs: JDK 17, the Android SDK with platform 37 and build tools, NDK 28 (`ANDROID_HOME`, `NDK_HOME`), and once

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
```

```bash
cd apps/desktop
pnpm tauri android build --apk --debug --target aarch64   # a test app, signed with the debug key of this computer
pnpm tauri android dev                                    # live on a phone with USB debugging, or in an emulator
```

The APK is in `src-tauri/gen/android/app/build/outputs/apk/universal/`. `adb install -r <apk>` puts it on a phone; or copy
it there and open it (Android asks to allow installing from that app). The version comes from `tauri.conf.json`.

**A release** is one command, on the computer that has the key:

```bash
export KASNAK_ANDROID_KEY=<path>/keystore.properties   # storeFile (with /, not \), password, keyAlias
sh apps/desktop/scripts/build-android.sh   # → target-android/release/bundle/android/Kasnak_<version>_android.{apk,aab}
```

- The key lives outside the repository. Without the variable, `gen/android/keystore.properties` (ignored by git) is read; without
  either, a release build stops. Never commit the key or its password; losing it means a new app identity.
- The `.apk` is for the releases page: phones and tablets with a 64-bit ARM processor. The `.aab` is for Google Play, which sends each
  device its own part; it also holds x86_64 for Chromebooks. 32-bit devices are left out, because the app was never tried on one.
- `$ANDROID_HOME/build-tools/<version>/apksigner verify --print-certs <apk>` must show the SHA-256
  `bc8e43982889c63c672e225972ff2f35c94b99ad8331d90ac12168fff44c1617`.
- Google Play must get [this same key](https://developer.android.com/studio/publish/app-signing) in Play App Signing before the app
  goes to open testing or production. Otherwise nobody can move between the file from the releases page and Play without uninstalling.
- A test app has another signature, so a release cannot be installed over it: save the designs outside the app, uninstall it, then install.

### Tried so far

29 December 2026, version 0.9.1 with the phone layout and touch input, in the Android 14 emulator (Pixel 7 size, web view
Chrome 113) on GitHub's Linux machines:

- **Test build**: start; draw a rectangle with a finger; zoom with two; lettering with the on-screen keyboard; save, then save
  again to the same file; open from the system's file list and from another app; export VP3 and DST; the share sheet;
  unsaved work offered again and restored after the app was ended; turned sideways.
- **Release build** (made smaller by R8): start, open from another app, export window, share sheet.

Not tried: a real phone or tablet, real fingers or a pen, a tablet-sized Android screen, Android 7 to 13, receiving a shared
file in another app.

## iPhone and iPad

Only on a Mac; GitHub does not build this app. Needs: Xcode with the iOS platform and a simulator, XcodeGen, CocoaPods, and once

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

```bash
cd apps/desktop
pnpm tauri ios build --debug --target aarch64-sim --ci   # an app for the simulator: no signing, no Apple account
xcrun simctl install booted src-tauri/gen/apple/build/arm64-sim/Kasnak.app
xcrun simctl launch booted org.kasnak.app
cargo clippy -p kasnak-desktop --target aarch64-apple-ios-sim -- -D warnings
```

The Xcode project is made from `gen/apple/project.yml`: change that file, then run `xcodegen generate` in `gen/apple`
(with the ignored `Externals` folder empty, or its build output ends up in the project). `TARGETED_DEVICE_FAMILY: "1,2"`
is what makes it an iPad app too. A build writes the file types into
`kasnak-desktop_iOS/Info.plist`; change them in `tauri.ios.conf.json` and `Info.ios.plist`. The icons are not transparent, because Apple refuses those:
`pnpm tauri icon src-tauri/icons/kasnak-icon-1024.png --ios-color "#F4EFE6" -o /tmp/icons`, then copy `/tmp/icons/ios/*` to
`Assets.xcassets/AppIcon.appiconset/`. The 1024 pixel one must have no alpha channel at all, not even an opaque one:
`ffmpeg -i in.png -pix_fmt rgb24 out.png`.

`kasnak-desktop_iOS/PrivacyInfo.xcprivacy` tells Apple that nothing is collected and why the app reads the date and size of files
(its own files and the ones the user picks). Code or a library that uses another of Apple's "required reason" APIs needs an entry there.

### Tried so far

29 December 2026, version 0.9.1 with the phone layout and touch input, test build, iOS 27.3 simulators (iPhone 17 and iPad Air
11-inch), 14 steps by script on each, the pictures looked at (`docs/ux/iphone-ipad-simulator.jpg`): start; draw a rectangle; pinch
to zoom; lettering with the on-screen keyboard; save, then save again to the same file; export VP3 and DST; the share sheet;
open with the file picker and with a tap in the Files app; unsaved work restored after the app was ended; turned sideways.

Not tried: a real iPhone or iPad, real fingers, Apple Pencil with a resting palm, a release build, iOS 16 to 26, receiving a
shared file in another app, two apps side by side on an iPad.

### What is left for a real device and the App Store

These need the owner's Apple account, so nobody does them without the owner:

1. Register `org.kasnak.app`, set `APPLE_DEVELOPMENT_TEAM` in the shell (not in the repository), switch on Developer Mode on
   the device, connect it and run `pnpm tauri ios dev "<device>"`. **Any build for a device may make certificates and profiles
   in the account**, because Tauri lets Xcode do that; the simulator build above does not.
2. Go through "Not tried" on a real iPhone and iPad.
3. `pnpm tauri ios build --export-method app-store-connect`, upload to App Store Connect, TestFlight, review.

## Testing

`tests/apps/README.md`: one command each for the browser at phone and tablet size, the Android app and the iPhone and iPad
app. What is covered, and what is not: `tests/apps/COVERAGE.md`.

## What only the owner can do

- **Google Play**: open a developer account (a one-time fee, identity check, Google's terms). A new *personal* account
  must run a closed test with at least 12 testers for 14 days in a row before the app can go public; an organisation
  account need not.
- **An APK outside Play**: Google is asking the makers of all Android apps to register, for every way of installing, country
  by country from 2027. The Play account covers it; without it people need extra steps in their settings.
- **The Android key**: it exists since 30 December 2026. Keep a copy of it and of its password in a second safe place.
- **Apple**: the developer account that already signs the Mac app; accept its current agreements, register
  `org.kasnak.app`, make a distribution certificate and the App Store Connect entry.
- **The licence question of D-121** (AGPL and Apple's store terms): decide before code from other people is merged.
- Store texts, pictures, age rating and the privacy forms: the app sends nothing, but the maker has to declare it.
