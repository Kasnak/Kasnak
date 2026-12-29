# Kasnak on Android, iPhone and iPad (PLAN.md D-121)

The phone and tablet apps are the desktop app's own crate (`apps/desktop/src-tauri`) built for Tauri 2's mobile
targets: the same engine, the same interface (`packages/ui`, phone layout: `docs/ui.md` "Phones and tablets"), no
limits of the web edition. What works, what is left out and why is in D-121. This file is the how.

| | Android | iPhone, iPad |
|---|---|---|
| State | built and tried in an emulator; see "Tried so far" | **never built, never run**: the code and configuration are ready, a Mac is needed |
| Identifier | `org.kasnak.app` | `org.kasnak.app` |
| Oldest system | Android 7 (API 24) with an up-to-date Android System WebView (Chrome 111 or newer) | 16.4 (the interface needs `color-mix()` and container queries) |
| Project | `src-tauri/gen/android` (in git, edited by hand) | `src-tauri/gen/apple`, made on the Mac by `tauri ios init` |
| Settings | `tauri.android.conf.json` over `tauri.conf.json` | `tauri.ios.conf.json`, `Info.ios.plist` over `tauri.conf.json` |

## How it is put together

- **Desktop only** (`cfg(desktop)` in `lib.rs`, a desktop target table in `Cargo.toml`): MCP, AI assistant, design
  library, updater, single instance, window state, Portrait. The front end asks `engine.platform === 'mobile'`;
  `apps/desktop/src/engine/host.ts` picks the phone host at build time (`TAURI_ENV_PLATFORM`).
- **Files** (`src/mobile.rs`): the pickers and "Open with" give an address (`content://…`, `file://…`), read through
  `tauri-plugin-fs`; on Android `FilesPlugin.kt` writes them, because through plugin-fs other apps see an empty file. An
  opened file is read once and has no place to save to, so the first Save asks; after that Save writes to the chosen
  file. The system pickers cannot filter by `.kas` or `.dst`, so every file can be picked and the engine says when it
  cannot read one.
- **Bytes to Rust**: Android's web view hides request bodies, so `ipc.ts` sends them as base64 there.
- **Opened from another app**: `RunEvent::Opened` puts the address in the same queue as a double-clicked file on a
  computer. Android has no type for `.dst` and friends and sends them as `application/octet-stream`, so Kasnak is
  offered for any such file.
- **Share…** in the export window: Android copies the files to the app's cache (`share/`) and opens the share sheet
  (`FilesPlugin.kt`, read-only FileProvider addresses). iOS uses the web view's `navigator.share`.
- **Closed by the system**: phones end apps in the background without asking. The autosave runs a few seconds after each
  change and stays until the design is saved, so the next start offers it back.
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

**A release** needs an upload key that lives outside the repository. `gen/android/keystore.properties` (ignored by git:
`storeFile`, `password`, `keyAlias`) is the place Tauri's guide uses; the signing block in `app/build.gradle.kts` is not
written yet because there is no key. Play wants an `.aab` (`--aab`), the releases page an `.apk` (`--apk`). Never commit the
key or its password; losing it means a new app identity outside Play.

### Tried so far

29 December 2026, version 0.9.1 with the phone layout and touch input, in the Android 14 emulator (Pixel 7 size, web view
Chrome 113) on GitHub's Linux machines:

- **Test build**: start; draw a rectangle with a finger; zoom with two; lettering with the on-screen keyboard; save, then save
  again to the same file; open from the system's file list and from another app; export VP3 and DST; the share sheet;
  unsaved work offered again and restored after the app was ended; turned sideways.
- **Release build** (made smaller by R8): start, open from another app, export window, share sheet.

Not tried: a real phone or tablet, real fingers or a pen, a tablet-sized Android screen, Android 7 to 13, receiving a shared
file in another app, a whole APK build on Windows (it was stopped before it finished).

## iPhone and iPad: what the Mac is needed for

Ready without a Mac: the code behind `cfg(mobile)` / `cfg(target_os = "ios")`, `tauri.ios.conf.json`, `Info.ios.plist`
(file types, no opening in place), the layout and touch input. CI checks that the Rust code compiles for
`aarch64-apple-ios`; that says nothing about whether the app runs.

1. Xcode with the iOS platform, its command-line tools and CocoaPods (`brew install cocoapods`);
   `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`; `pnpm install`.
2. `cd apps/desktop && pnpm tauri ios init`, then commit `src-tauri/gen/apple`.
3. App icons (Apple refuses transparent ones):
   `pnpm tauri icon src-tauri/icons/kasnak-icon-1024.png --ios-color "#F4EFE6" -o /tmp/icons` and copy
   `/tmp/icons/ios/*` to `src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset/`.
4. `pnpm tauri ios dev "iPhone 17"` and an iPad simulator: start, draw, letter, save, open again, export DST and PES.
5. Set `APPLE_DEVELOPMENT_TEAM` (in the shell, not in the repository) and run on a real iPhone and iPad.
6. Check what could not be checked here:
   - opening from Files, Mail and "Share" in another app: `.kas`, `.dst`, `.pes`;
   - saving, then saving again to the same file, also after the app was in the background;
   - **Share…**: if the web view offers no `navigator.share` with files, a small Swift plugin like `FilesPlugin.kt` is needed;
   - pinch, pan, Apple Pencil with a resting palm, long press for the menu, double tap;
   - the keyboard over the text field, the notch and the home bar, turning the device, two apps side by side on iPad;
   - leaving the app with unsaved work and coming back after the system closed it.
7. `pnpm tauri ios build --export-method app-store-connect`, upload to App Store Connect, TestFlight.

## What only the owner can do

- **Google Play**: open a developer account (a one-time fee, identity check, Google's terms). A new *personal* account
  must run a closed test with at least 12 testers for 14 days in a row before the app can go public; an organisation
  account need not.
- **An APK outside Play**: Google is asking the makers of all Android apps to register, for every way of installing, country
  by country from 2027. The Play account covers it; without it people need extra steps in their settings.
- **The Android upload key**: make it, keep a copy in a safe place, never in the repository.
- **Apple**: the developer account that already signs the Mac app; accept its current agreements, register
  `org.kasnak.app`, make a distribution certificate and the App Store Connect entry.
- **The licence question of D-121** (AGPL and Apple's store terms): decide before code from other people is merged.
- Store texts, pictures, age rating and the privacy forms: the app sends nothing, but the maker has to declare it.
