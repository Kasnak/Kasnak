# Tests of the phone and tablet apps

Scenarios are written once, in `scenarios/`, and use the app by touch, the way a person does. They run in three places:

| Where | Command | Needs |
|---|---|---|
| Browser (fast) | `node tests/apps/run.mjs browser [phone small tablet]` | a Chromium: `npx playwright install chromium-headless-shell`, or `CHROMIUM=<path>` |
| Android app | `node tests/apps/run.mjs android --apk=<debug apk>` | an emulator (or device) with `adb`; the apk from `docs/mobile.md` |
| iPhone, iPad app | `node tests/apps/run.mjs ios <simulator id> --app=<Kasnak.app>` | a Mac with Xcode and `xcodegen`; the simulator build from `docs/mobile.md` |

Without an option every scenario runs upright and sideways. `--upright`, `--sideways`, `--only=<words>`, `--files=tools,windows`,
`--times=3`, `--url=<running dev server>`, `--out=<folder>`. A failure leaves a picture in the output folder.

The browser runs the interface of the phone app with the real engine (WebAssembly) at the size of a phone or tablet. It
cannot show what belongs to the system: keyboards, file windows, the share sheet, being closed in the background, files from
other apps, pictures into embroidery. Those scenarios say `on: ['android', 'ios']`.

`COVERAGE.md` lists everything the apps can do and names its scenario. `AppCoverage.test.ts` (part of `pnpm test`) fails when
something is missing there.

## What the tests cannot show

- **A real device:** real speed, Apple Pencil, sharing to installed apps. All runs are on emulators and simulators.
- **iPhone, iPad:** Apple's test finger moves only in one straight line, so freehand shapes are drawn on Android and in the
  browser. A simulator reports the keyboard of its Mac, so hints like "Ctrl+Enter" show there.
- **Android:** drags outside the canvas are made by the system (`adb shell input`). Touches of Chrome's debug protocol that
  scroll a page can stop the web view of an emulator from drawing until the app starts again. Without a graphics chip start
  the emulator with `-gpu swangle_indirect`: `swiftshader_indirect` of version 37.3.10 crashes when Final look opens. Better is a Mac with
  Apple silicon: `system-images;android-35;google_apis;arm64-v8a` with `-gpu host` and an app built with `--target aarch64` is
  several times as fast. For two devices at once start each run with its own `ANDROID_SERIAL` and `--out`.
- **The video of the sewing on a device:** the app lets no page play a video, so there its pictures are only counted. The
  file is kept beside the results (`…-title.mp4`, `…-plain.mp4`, `…-plain.gif`): look at its end.
- **No scenario yet:** the panel of the angle lines, managing styles, turning a hoop, hoop shapes and favourites, own fabrics as
  files, thread charts from a file, renaming and deleting colour sets, renaming cards, dragging a whole group.

## Writing a scenario

```js
export default [{ name: 'What the user sees', async run(app) { … } }];
```

- `on` = the platforms (default: all), `broken: "why"` = a known fault keeps it from running, `start: { language, files }`, `upright: true` = not sideways too, `sideways: true` = only sideways, `keyboard: true` = needs a
  real keyboard.
- Only touch: `app.press(/^Name$/, selector?)` finds a control by the name the user reads, scrolls to it and fails when a finger
  cannot reach it (covered, outside the screen, switched off). Never click with `app.ev`; use it only to read.
- `app.type`, `app.choose(select, /entry/)`, `app.drag`, `app.pinch`, `app.rotate()`, `app.again()` (restart, what was saved stays),
  `app.keyboard(true)`; shared steps are in `steps.mjs`: `intoEditor`, `addText`, `draw`, `command(app, id)`, `undoable`.
- Judge results, not that nothing crashed: `app.design()` (the objects in the engine), `stitches(app)`, the bytes of
  `app.savedFile('.vp3')`, what is on the screen. An error in the page fails every scenario by itself.
- Wait with `until`, never with a long `sleep`. A scenario starts from a fresh installation and must not need another one.
- Break the feature once on purpose and see the scenario fail.
- Test data is our own: drawn in `pictures.mjs`, made in the scenario, or from `tests/samples`.
