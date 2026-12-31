# Changelog

All notable changes to Kasnak are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

Every build handed out gets a new version (PLAN.md D-65): the minor number goes up with new
features, the last number with fixes. The version is shown in Help ▸ About, in Settings, in
Windows' Settings ▸ Apps and in the installer's file name. A "+" after the commit in About means
the build was made from uncommitted changes.

## [Unreleased]

### Added
- **About Kasnak** links to the privacy page, in every language.
- **AI assistants can turn a picture into embroidery** (`digitize_image`, PLAN.md D-124): over MCP and in the in-app
  assistant, with the same function and starting values as the app's own panel. In the open window it takes the design's
  tracing image, so an assistant still reads no files there. AI and MCP stay optional and off until you turn them on.

### Changed
- **The video of the sewing is an MP4 or a GIF** (it was WebM, which many apps do not take), and it has every picture.
  It was filmed live, so a phone that could not follow lost most of it: only the title, or a word without its last
  letter. Now a slow device takes longer instead. The last picture shows the finished piece without the needle on it.
- **Phones have their own layout** (PLAN.md D-121): the canvas gets most of the screen, the tools sit at the bottom
  (on the left when the phone is held sideways), and the properties and the sewing order open one at a time from a
  bar above them. Phones and tablets start with large touch targets. A narrow window on a computer looks the same.
- **Tablets start in the Guided style:** with large touch targets the tool bar of the other styles is longer than the
  screen. A style you picked yourself stays.
- **AI assistants see more of a design** (MCP and the in-app assistant): `render_preview` zooms to objects or to a part,
  shows where thread piles up, uses the fabric colour, and can draw the exported machine file itself. After an export the
  answer says what is in the file: stitches, colour changes, trims, size and thread order.

### Fixed
- **Long menus scroll:** in a low window, and with large touch targets on a tablet, the last entries of View and File
  were below the edge of the screen.
- Phones and tablets no longer correct the spelling of lettering, which could change a name.
- **AI assistants clear warnings and open up old files** (MCP and the in-app assistant): `run_validation` can answer with the
  calls that clear the problems, tried out on a copy first, and `shape_objects` turns the stitches of a machine file into
  fills, satins and lines. A thread added together with a text or a shape no longer gets that object's name.
- **Number fields in the tool bar on Android:** a tap on one (Sides, Points, Size …) opened the menu of the canvas instead of
  letting you type. Fields now have the system's own menu (copy, paste).
- **Typing on an iPhone:** in long windows (Export, Print / PDF) the open keyboard hid the field being typed in; it now stays
  in sight. A tap just beside a button, which an iPhone gives to the button, was lost while the keyboard was open. In
  number fields the cursor blinked below the field. Held sideways, the top bar could stay away after typing (Arabic, Hebrew),
  and the card of a lesson was squeezed flat; it now shows the name of the step.
- **Drawing on an iPad after typing:** a tap on the canvas that closed the keyboard could stop all drawing until Kasnak was
  started again (every stroke zoomed instead), and the menu opened by itself. On a tablet held sideways the sewing order
  and the bars on the canvas now make room while you type: they covered the text and the card of a lesson.
- In the Guided style the machine and fabric buttons were squeezed to dots when the top bar was short of room.
### Added
- **Fingers and pens on the canvas** (PLAN.md D-121): two fingers zoom and move the view, one finger draws and selects,
  handles and points are easier to hit with a finger, and tools that ended only with the Enter key have **Done** and
  **Cancel** buttons. After a pen was used, a finger moves the view and a resting palm does nothing. The mouse works as before.
### Added
- **Kasnak for Android, iPhone and iPad**, first version (PLAN.md D-121, `docs/mobile.md`): the whole editor with the
  engine of the desktop app and without the web edition's limits. Designs and machine files open from the file picker or
  from another app, and the export window can hand the result to another app (**Share…**). Not in it: AI assistant and
  MCP, portraits, the design library, USB sticks and updates from inside the app. Tried in
  emulators and simulators only, not yet on real devices, and not yet in any store.
### Fixed
- **First try of the phone app** (PLAN.md D-121), all of it on touch screens:
  - The apps for phones and tablets start in **English** and ask for the language on the first screen, with the phone's own
    language one tap away. A language you chose stays. The computer and web editions still follow the system's language.
  - **Finishing a text:** a tap anywhere outside the box finishes it, and there is a **Done** button. Before, the tools
    came back under the tapping finger and it pressed one of them. Ctrl+Enter is mentioned only while a real keyboard is
    connected.
  - **The font list opens on the screen** (it opened beside it) and without the on-screen keyboard. The machine list, the
    command search and the other lists that open beside a panel do the same.
  - **The lessons can be done with a finger:** their own wording for touch in every language, no Ctrl, Delete key or
    pointing; each step opens the panel it is about; the lesson no longer lies on the design of an upright phone.
  - **An iPhone held sideways** gets the arrangement for that; it kept the upright one. Its page no longer grows when a small
    text field gets the focus.
  - **The sewing preview shows the sewing:** on a phone its controls take one swipeable row each. Before, they covered the
    whole design on a small phone.
  - Typing with a phone held sideways: the floating bars make room for the canvas. On an iPhone the app, its windows and
    the command list now end above the keyboard, as on Android.
  - An iPhone held sideways kept the empty margins of the upright phone, a fifth of its screen, and none beside the camera.
  - Lessons: a step about a list waits until the list is left, not until it is touched.
  - On an iPhone and iPad the first tap on a row of the command list, the font list, the motifs and the text shapes did
    nothing: the row lit up and showed its pin as if a mouse pointed at it, and iOS swallows a tap that does that.
  - Turning the phone while typing keeps the text box in sight, and leaving the app in the middle of a word keeps the word.
  - The full-screen windows, such as Final look, fit an iPhone held sideways: their Close button was outside the screen.
  - A tap on one piece of a freshly digitized picture could hit the piece's bin; the bin now shows for a single piece only.
  - The mouse hints in the status bar no longer show on tablets.
  - Searching a font with an iPhone held sideways shows the fonts found: its keyboard left room for the search field only.
  - The cards of the sewing order **move after a short hold**; a quick swipe scrolls the strip. Before, a tap could hit a
    hidden button of the card.
- **Phones and tablets say "tap" instead of "click"** (PLAN.md D-121), in every language: help, hints, messages and commands
  tell what a finger does (tap, tap twice, hold, two fingers) and no longer speak of a mouse. Computers keep their words.
- **Found by the new app tests** (`tests/apps`), on touch screens:
  - A **comment** can be written: its box closed again right after the tap.
  - **Fill with holes** and **Appliqué** have Done and Cancel like the other drawing tools.
  - **Undo while drawing** takes back the last point (as Backspace does). It took the object drawn before.
  - An **angle line** can be deleted from its menu (hold the finger on it), and the **shape builder** has a Remove areas
    button for what Alt does on a keyboard.
  - A **small shape or letter** can be moved: its rounding, angle and size handles lay over it. They come back when you zoom in.
  - The panel of a function takes the place of the properties. It lay on the design, or above the screen.
  - Messages use the width of the screen, the element keys menu shows its keys, the pen closes its tool group.
  - Notes about keys (Ctrl, Alt, Esc, F1) show only while a real keyboard is connected.
  - Help opens above an open lesson, not under it.
  - **Sliders** in the properties work on Android. The knob moved, but the design kept its old value. A finger that
    scrolls the panel and starts on a slider or its name changes nothing.
  - Android's bar with **Copy, Share, Select all** goes when you leave a number you tapped. It stayed over the design, and
    came back after every save.
  - **A tap beside the text no longer makes a copy of it.** On an iPhone about one tap in three also pressed "Duplicate", which
    had moved under the finger.
  - On an iPhone a **number below zero** can be typed: the keyboard for places and angles had no minus key.
  - The lesson about shapes shows its colours on a tablet held sideways: they were under the name of the shape.
  - A slow tap that ends a text on a phone held sideways no longer presses Undo, which comes back under the finger.
  - **Points placed quickly** no longer end a line on Android, which calls two taps up to 100 px apart a double tap. Two
    quick taps on a button no longer select its words.
  - **Print / PDF** shows no broken preview on Android, which cannot show a PDF inside an app. Saving works as before.
  - **Holding a finger on a shape** opens the menu of that shape on an iPhone and iPad too. It was the menu of the empty canvas.
  - The **buttons of a window** can be reached while the keyboard is open on a phone held sideways, the command list ends on
    the screen, a machine found by its name is in sight, and the lists of machines and checks are not wider than the phone.
  - **Final look** shows all its settings on a phone, where they were cut off below the screen, and more of the picture on
    a small one.
  - Switches, sliders, links, colours and the buttons in the sewing order are large enough for a finger, and the header of
    the sewing order scrolls on a tablet. A line can be finished while the properties are open.
  - "Gaps" and other small windows stay on a small phone held sideways. Their upper part was off the screen.
  - **Click order** can be used with a finger: the bar of the selected object is out of the way, and its instructions are
    readable. "Paste image" no longer asks for Ctrl+V where there is no keyboard.
  - On a tablet held upright the bar above the selection scrolls instead of leaving the canvas, and the status line drops
    what has no room instead of cutting it off.
- **Mirror symmetry:** "Both" no longer puts a copy exactly on the shape, which sewed it twice. Designs already saved stay as
  they are.
- **Shrink to fit the hoop** leaves room at the edge. The design still came too close to it, so the check stayed.
- **Pen (curves)** works again after Add, Delete or Convert point: the command did nothing.
- The size under the selection is in the unit you chose; it was always in mm. A position of zero no longer shows as "-0".
- **Split object at the needle** works anywhere on a slanted fill. A cut that took off a corner was refused.
- Kasnak reads the `.kasthreads` files it writes, also those written before.
- A letter or a `.kas` file named `.dst`, `.exp` or `.tap` is refused; it opened as a design of nonsense stitches.
- **Messages such as "Saved" no longer cover the sewing order:** they sit at the bottom of the canvas again, above
  the strip and its buttons. Since the new look (0.4.0) they lay over the strip.
### Fixed
- Portrait (faceless): **glasses look like the real ones** (PLAN.md D-122). Lenses keep their own shape (round,
  square, drop), also on a turned head, and frames are sewn about as thin as they are instead of as a thick mask.
  Sunglasses get dark lenses.
- Portrait (faceless): **a shirt or its print no longer melts into the skin.** A beige or pink shirt keeps a colour
  and a thread of its own next to the arms and the neck, and prints belong to the shirt.
- Portrait (faceless): **a white or grey patch in a beard is sewn in its own colour** (from the middle detail level)
  instead of the hair's.

## [0.9.1] — 2026-12-20

### Added
- **The lessons for beginners in every interface language** (PLAN.md D-119): Deutsch, Español, Français, 中文（简体）,
  中文（繁體）, 日本語, 한국어, Русский, Українська, Ελληνικά, Tiếng Việt, العربية, עברית, हिन्दी and ไทย had them in
  English; now the card speaks the language of the interface. The button names in the text are the real buttons' own
  names. In Arabic and Hebrew the card reads right to left and names the sides as they are in the mirrored interface
  (the tools on the right, the panel on the left). Translated by machine with each language's embroidery words
  (`docs/i18n-glossary.md`); **no native speaker has read them yet**, so corrections are very welcome.

### Fixed
- **Top bar in 中文, 日本語, 한국어 and ไทย:** at some window widths the buttons on the right lay over undo, redo and the
  quick strip (in Japanese at 1366 px, the "get the desktop app" button). The bar now makes room in these languages the
  way it does in the others: it folds that button to an icon, then shortens the pickers. Other languages are unchanged.
- The last step of the first lesson said to click "the blue button" in the export window. That button is blue in only
  one of the three looks (amber in the default one), so the text now says "the button at the bottom of the window",
  in English, Turkish and every other language.

## [0.9.0] — 2026-12-20

### Added
- **Convert to objects** (PLAN.md D-118): a design opened from a machine file (DST, PES, VP3, JEF, EXP, …) can be turned
  back into satin columns, fills, running and triple runs, so it can be resized and changed and the stitches are worked
  out again with the right density. Select the imported stitches and choose *Convert to objects…* (Shape menu, right
  click, or the button in the properties): the panel shows the stitches before and after side by side and what was found.
  Underlay and travel are left out (Kasnak sews its own), what is not recognised stays as stitches, and the original
  stitches stay hidden in the design until you delete them. One undo step; nothing changes until it is used.
- **Lessons for beginners** (PLAN.md D-119): four short lessons, each 1 to 3 minutes, for people who have never
  digitized: your first design, shapes and fills, from a picture (desktop app) and getting it on fabric. A small card
  beside the canvas says what to do and a soft ring marks the real button; you do every step yourself and the lesson
  moves on when it has happened. Pause, skip or start over at any time. Offered once on the first start, then in
  Help ▸ Lessons for beginners and on the empty hoop. English and Turkish.
- **Twelve more interface languages (beta)** in Settings ▸ Language, each in its own name: 中文（简体）, 中文（繁體）,
  日本語, 한국어, Русский, Українська, Ελληνικά, Tiếng Việt, العربية, עברית, हिन्दी and ไทย (PLAN.md D-116). If your
  system uses one of them, Kasnak starts in it. They were translated by machine with the words of each country's
  embroidery trade; **no native speaker has checked them yet**, so corrections are very welcome
  (`docs/i18n-glossary.md`).
- **Arabic and Hebrew read right to left:** the whole interface mirrors (toolbars, panels, menus, dialogs, the
  sewing order), while the design canvas, the rulers, the stitch player and numbers stay as they are.
- Number fields also read digits typed on an Arabic keyboard (٠١٢…).
- **Lettering in Russian, Ukrainian, Belarusian, Bulgarian, Serbian, Macedonian, Kazakh, Greek and Vietnamese**
  (PLAN.md D-115). Kasnak Sans and Kasnak Block have the Cyrillic letters, drawn in their own style. Twelve more built-in
  fonts have all of Cyrillic (four more the Russian letters), five have Greek and nineteen have Vietnamese, as far as
  the font they were made from has them.
- A text in one of these languages finds a font that has all its letters: new text in Kasnak Sans changes font only
  when a letter is missing, and other text offers the font in the text panel.
- Designs already saved sew exactly as before: no letter that a font had has changed. One exception on purpose: text that
  sewed empty boxes for missing letters now sews those letters (the text panel already warned about them), so the rest of
  that line moves.
- **Arabic lettering**, also Persian and Urdu, with two fonts made for embroidery (PLAN.md D-117): naskh (from 14 mm)
  and kufi (from 12 mm). Letters take their joined forms, lam and alef become one letter, dots and vowel marks sit where
  they belong, and letters that join are sewn in one go, without a cut between them. Numbers and Latin words inside
  Arabic text keep their own order.
- **Hebrew lettering** with two fonts, sans (from 10 mm) and serif (from 12 mm): vowel points and the shin and sin dots
  sit where they belong (PLAN.md D-117).
- **Thai lettering** with two fonts, modern (from 10 mm) and traditional with loops (from 12 mm): tone marks and vowels
  stack above and below their consonant.
- **Hindi lettering** (Devanagari: also Marathi, Nepali, Sanskrit) with two fonts, from 12 mm: conjuncts and vowel signs
  come out right, and the headline joins a word into one piece sewn without a cut.
- New text typed in Arabic or Hebrew takes the font for it by itself and stays centred, like other new text; the text
  field writes and edits from right to left. The font list has groups for Arabic, Hebrew, Thai and Hindi.
- **macOS: Kasnak's menus are in the Mac menu bar** (File, Edit, Arrange, Shape, Decorate, View, Window, Help), in the
  app's language, with ⌘ shortcuts, greyed-out items and ticks. On a Mac the window no longer draws its own menus.

### Changed
- **Studio is the default look** for new users and for everyone who never picked one: the full menu bar and docked
  panels. A look you chose in Settings ▸ Style stays as it is.
- **macOS: signed and notarized by Apple.** The Mac download opens without the "can't be opened" warning.

### Fixed
- **A design sews the same on every computer** (PLAN.md D-120). Windows, macOS, Linux and the web app each rounded
  the last digit of some sums (angles, distances) a little differently, so the same design could sew a few stitches
  differently on each: 11 of Kasnak's 69 test designs differed between the Windows app and the web app. New designs
  (generation defaults version 10) now use the same arithmetic everywhere, and all 69 sew identically. Designs saved
  before keep sewing exactly as they did on the computer that opens them, until you click **Update** in the Design
  panel.

## [0.8.0] — 2026-12-16

### Added
- **Chinese, Japanese and Korean lettering**, with nine fonts made for embroidery (PLAN.md D-112): simplified and
  traditional Chinese (plain, brush, regular script), Japanese (plain, brush) and Korean (plain, serif, pen). Every
  stroke is a satin column, crowded characters get thinner columns so they stay readable, and the letter height is the
  height of the characters. Below 10 mm (Korean 8 mm) the plain fonts sew a running stitch.
- New text typed in one of these languages takes the right font by itself. A text with characters its font lacks says
  which ones, with a button for a font that has them. The font list has groups for Chinese, Japanese and Korean.
- Vertical text in these fonts is set as in print: characters in square cells, punctuation and brackets in their vertical
  form, columns from right to left.
- Command line: `kasnak census --chars` checks the characters you give.

### Fixed
- **The `8` of Kasnak Script** was sewn as two solid lumps, up to 47 threads on top of each other; it now has its two open
  loops. The same for `ð` in Kasnak Serif and Kasnak Bubble and for the tail of `y` in Kasnak Script (PLAN.md D-113).
- The thread from one part of a letter to the next, for example from `Â` to its accent or between the feet of the script
  `M`, is now cut or hidden instead of sewn across the open cloth: a third of the visible thread is left. Letters with
  accents get a few more cuts.
- The program held every built-in font twice; now once. With the new fonts that saves about 20 MB per download.
- Designs already saved sew as before. To get both corrections in one, open it and choose *Update* under "Made with older
  stitch defaults" in the Design panel.

## [0.7.10] — 2026-12-16

### Changed
- **Right-click curve points round like in an embroidery program**: three clicks make a true arc, right clicks
  around a circle give a circle, and the line leaves a corner already turning. In Closed / Open shape, Line, Satin
  line, the satin column, the pen and Reshape (PLAN.md D-110). Shapes already drawn do not change.
- A right click is always a plain curve point, also when the mouse slips; only the left button pulls handles.

### Added
- **Kasnak Web** at https://app.kasnak.org, always on the newest version (PLAN.md D-108). A page that stays open
  shows the same "Update to …" button as the desktop app; it keeps every open design and opens them again.
- Help ▸ About links to the source code.
- app.kasnak.org counts visits, without cookies and without anything about your designs (PLAN.md D-111). Settings says
  so. The desktop app still sends nothing.

### Fixed
- Kasnak Web: designs survive a reload. Changes are autosaved within two seconds and when the page is hidden (before:
  once a minute), and a reloaded page carries on where it was without asking.
- Restored work can no longer be lost by a second reload: the old copy goes only once the new one is stored.
- Desktop: opening a file no longer deletes the autosaves of the other tabs, nor unsaved work from a crash that was
  not restored yet (for example when Kasnak was started by double-clicking a design).
- Closing the "Restore unsaved work?" question keeps the work and asks again next time; only Discard throws it away.

## [0.7.9] — 2026-12-16

### Changed
- A **new icon**: a leaf in an embroidery hoop, stitched by Kasnak itself. Very small sizes show only the hoop
  and the leaf, so it stays clear in the taskbar.
- Kasnak's code and releases are now in one public place, github.com/Kasnak/Kasnak, and new versions look
  for updates there.

### Fixed
- **Letters sew with much less thread where strokes cross or meet** (t, f, x, H, A…): up to 13 layers on
  one spot before, about 8 at most now in the default font. The letters look the same. The serif, script,
  brush and hand fonts improve too, but some of their letters still have thick spots.
- Running-stitch letters no longer get 0.1 mm stitches inside, which could break the thread.
- Importing an SVG, PDF or DXF drawing uses a thread you already have in the same colour instead of adding
  a second one, so the machine no longer stops for it.

The two lettering fixes apply to new designs. A saved design sews exactly as before until you choose
"Update to current defaults".

## [0.7.8] — 2026-12-15

### Added
- An **update button** in the top bar while a newer Kasnak is out ("Update to 0.7.8"): one click
  downloads it and restarts. Its menu shows what's new or skips that version. Kasnak now looks for
  updates at every start and every 6 hours while it is open, not once a day (PLAN.md D-104).

## [0.7.7] — 2026-12-14

### Added
- Portrait (faceless): a **Detail** slider from 1 to 5 (PLAN.md D-102). 1 keeps only the
  shapes (hair, skin, clothes); 2 adds glasses and full beards; 3, the default, adds moustaches,
  goatees and the thin detail lines; 4 and 5 add more lines (folds, collars, sleeve edges) and
  keep smaller accessories. The face never gets eyes, a nose or a mouth. In the CLI:
  `kasnak digitize --style portrait --portrait-detail 1-5`.
- Portrait (faceless): **glasses**. They are found in the photo itself, both lenses, the bridge
  and the arms to the ears, made symmetric, and sewn on top of the face: thin metal frames as a
  triple running stitch, thick frames as a narrow satin (at most 1.5 mm). The lenses stay open,
  so the face shows through, and the arms end at the head's outline. When the photo has no clear
  pair of glasses, none are drawn.

### Fixed
- Portrait (faceless): glasses no longer turn into a dark or grey blob at the temple, and
  short-cropped hair against a light wall no longer leaves a white patch on top of the head.
- Portrait (faceless): a goatee, and the moustache with it, now show (at detail 3 and up) as
  clean shapes stitched on top of the face, without the lips; before, facial hair smaller than a
  full beard was dropped.
- Fills no longer show a thin light line along their rows, as seen across faces and shirts in
  portraits (PLAN.md D-103). Where a hole or notch splits a fill into sections, the section sewn
  later now starts beside the finished one instead of ending there, so its last row no longer
  lies uncovered on top. A few designs get a cut or two more where that is the only way round.
- Large fills no longer leave a long straight thread lying along their rows underneath. Where
  the needle travels under the top rows (inside the underlay, or from it to the start of the
  top layer), it now crosses the rows in short zig-zag steps so they tack it down, instead of
  lying between two rows where it could peek out on the fabric, especially with light thread.
- Both fixes come with new stitch defaults (version 7) for new designs. Designs you already
  saved sew exactly as before until you choose "Update to current defaults".

## [0.7.6] — 2026-12-14

### Added
- Image to embroidery: a new style, **Portrait (faceless)** (PLAN.md D-101). From an ordinary photo of one or more
  people it makes a low-detail design like the "faceless portrait" shirts: the background is
  gone, hair is one flat dark area, face and skin one flat skin colour with no eyes, nose or
  mouth, each garment its own colour, plus a few thin stitched lines for folds, seams, hands and
  hair. Usually 4–7 threads, 90 mm tall by default (a chest print), sewn clothes → skin → hair →
  details, at most 6 thread layers. It uses a small person-recognition model built into the
  desktop app (Google MediaPipe Selfie Multiclass, Apache-2.0; it runs on your computer, nothing
  is uploaded). Desktop app and `kasnak digitize --style portrait` only for now; the web version
  does not offer it. The CLI also gets `--style` and `--height`.

### Changed
- The sew-out simulator has its own **Sew-out** button in the top bar, next to Final look and
  Export. One click opens it and starts playing; click again to close it. View ▸ Sew-out
  simulator and Ctrl+Shift+R still work and open it paused.

### Fixed
- Realistic previews, PNG exports, production sheets and Explorer thumbnails no longer show a
  darker diagonal band across a one-colour fill. Fill rows lie half a thread apart, and a fill
  section sewn towards the light showed only the dark sides of its threads; both sides of a
  thread are now lit alike, and a colour's drop shadows no longer fall on its own threads.

## [0.7.5] — 2026-12-13

### Changed
- Windows (PLAN.md D-100): updating from inside Kasnak no longer runs the setup. Kasnak downloads only its new
  program files (signed, as before), swaps them in while it runs and restarts by itself as the new
  version: no installer window. An install for everyone asks once for administrator rights. If
  anything goes wrong, the old files are put back and nothing changes. Settings and designs are
  kept. Kasnak 0.7.3 and 0.7.4 still update once more through the setup.
- macOS and Linux update themselves too: Help ▸ Check for updates finds the new version, Kasnak
  replaces its app (Mac) or AppImage and restarts; a .deb install asks for your password once.
  Every update is signed and checked first. Mac and Linux copies from 0.7.3 on find it by
  themselves; older ones need it installed once by hand.
- Release builds for Windows, Linux and macOS run side by side, and the Linux build uses more
  cores: a release takes about 10 minutes instead of 17.

## [0.7.4] — 2026-12-13

### Changed
- Windows installer (PLAN.md D-99): run by hand while Kasnak is installed, it no longer finishes by itself. It shows
  the installed version and its folder and asks what to do: update to the new version (the default;
  settings and designs kept, no uninstall first), repair (install the files again and restore the
  shortcuts) or uninstall. An older setup over a newer Kasnak says so and installs only if you
  choose it. Updates and repairs end on the Finish page with "Run Kasnak". A first install still
  asks for the folder (your own Programs folder, or Program Files for everyone). Updates from inside
  Kasnak stay quiet: a progress bar, then Kasnak opens again.

### Fixed
- Uninstalling Kasnak after it was updated no longer leaves `.kas` files linked to the removed app.

## [0.7.3] — 2026-12-13

### Changed
- In-app updates have a public home (PLAN.md D-98): Kasnak looks for new versions in the public
  repository Kasnak/kasnak-releases, where every release is published with its signature. From
  0.7.3 on, Help ▸ Check for updates (and the daily check) finds and installs new versions without
  a setup file sent by hand; older copies need 0.7.3 installed once.
- The start card on an empty design ("Let’s make something") has a close button; it stays closed for
  that design until Kasnak restarts.

## [0.7.2] — 2026-12-13

### Added
- Hide or lock a whole colour (PLAN.md D-97): each colour block in the sewing-order strip has an eye
  and a lock that act on every object of that colour in one undo step (a half state shows when only
  some are hidden or locked).
- A gear in the corner where the rulers meet opens the ruler settings: lengths in mm, cm, inches or
  inch fractions, rulers and grid on or off, grid spacing. Centimetres are new and reach the rulers,
  size fields and readouts; stitch settings such as row spacing stay in millimetres.

### Changed
- The design library lists the most recently changed designs first by default (it was by name).
  A sort you picked yourself stays as it is.

### Fixed
- The satin column's preview shades the band between its two sides again; with curved sides it
  shaded the bulge of each side instead. Open lines drawn with the pen or pencil are no longer shaded
  while you draw them.

## [0.7.1] — 2026-12-13

### Changed
- Final look shows the finished piece (PLAN.md D-96): only the stitching you see once it is sewn
  (no underlay, travel or lock stitches peeking through), with fills and satins closed up the way
  sewn thread lies, in every scene and in the exported PNG. "Show all stitches" switches back to
  every stitch as on the canvas. The canvas and machine files are unchanged.

## [0.7.0] — 2026-12-13

### Added
- Final look ("Son hali", PLAN.md D-82): a labelled button next to Export (Alt+Shift+P) opens the
  finished embroidery full-window, without the hoop, grid or editing marks: close up on fabric in
  the design's fabric colour, on every garment (T-shirt, polo, hoodie, cap, tote and more, with
  colours, front / back and placements) or on your own photo. Zoom from fit to true size and up
  to 16× for sharp close-ups of the stitches; export the scene as a PNG. It replaces the
  unlabelled "Preview on product" icon, and the Fabric button has its own icon now.
- Quick actions above the selection (PLAN.md D-83): the small bar over a selection now starts with
  the stitch type (one click to change it), the thread, Edit points, Simplify and Duplicate, and
  More…, which opens the command list filtered to what fits the selection. Settings › Canvas turns
  it off.
- Export several formats at once (PLAN.md D-84): tick any number of file types (or All formats) in the
  Export dialog. On the desktop you pick one folder and every format is written there with the same
  name; files already there are never replaced (a new one gets " (2)"). On the web each file downloads,
  or all of them as one ZIP. Limits a format cannot hold are shown on its row. A format that fails
  does not stop the others.
- Four brushes next to the pencil (PLAN.md D-85): the **fill brush** (B) paints fills in the active
  thread that merge with touching fills of the same thread (Alt erases); the **smooth brush**
  (Shift+S) takes the wobble out of the part of a line you brush; the **path eraser** (X) cuts away the
  brushed part of a line (on a fill it cuts a notch); the **join brush** (Shift+J) joins two open ends
  or closes a line.
- Shaping tools (PLAN.md D-86): the **shape builder** (W) merges, splits or removes the areas of
  overlapping shapes by dragging across them; **round corners** with a handle inside each corner while
  editing points, or Shape › Round corners… (round, inverted or chamfer, with a live preview);
  **Transform again** (Ctrl+Shift+D) repeats the last move, turn, scale or mirror, copies included, so
  rows and rings of copies build up quickly; the **rotation centre** can be dragged anywhere (click the
  rotate handle to show it) and snaps to points and centres.
- Crash logs and Help › Report a problem… (PLAN.md D-87): when Kasnak fails it keeps a short log
  (newest 10, your user name removed from paths); a failing screen shows a calm message with Reload,
  and the next start offers to report it. Report a problem builds a report you can copy or open as a
  GitHub issue in your browser. Kasnak never sends anything by itself.
- Ripple fill (PLAN.md D-88): a light fill of open running-stitch rows that follow the outline inward,
  3 mm apart, or one spiral; single or triple run, no underlay.
- Shape › Break into columns: turns a satin shape, or the satin letters of a text, into the two-rail
  columns it is sewn as, each one editable, in one undo step.
- The Windows installer asks who Kasnak is for: "Just for me" (the default, in your own
  Programs folder, no administrator rights and no Windows permission prompt) or "For everyone on
  this PC" (Program Files, one permission prompt). Updates, by hand or from Help ▸ Check for
  updates, keep the installed Kasnak where it is and ask nothing; installs from 0.3–0.6 are for
  everyone and keep updating there with one prompt.
- `kasnak measure --travel` lists every visible travel run with its length, the objects on both
  sides and the step that laid it, plus the objects on both sides of each cut.
- Machines by brand and model (PLAN.md D-92): 252 machines, from home machines to industrial
  multi-head ones (Brother, Baby Lock, Bernina, Janome, Elna, Husqvarna Viking, Pfaff, Singer,
  Tajima, Barudan, ZSK, Happy, Ricoma, SWF, Melco and more), with the hoops that come with each
  machine and the ones sold separately. Search by brand, model or format; "Find my machine" in the
  welcome dialog.
- Custom hoops: rectangle, oval or round, in mm or inches, editable, starting from 275 standard hoop
  sizes; turn a hoop 90°; the size the machine can really sew is shown under the hoop.
- "N spots over 6 thread layers" check with a one-click fix, Reduce thread stacks (PLAN.md D-93):
  it thins the stacks of any design, old ones included, in one undo step; also an AI tool.
- Two new checks with one-click fixes (PLAN.md D-94): lettering below its font's size range ("Use
  Kasnak Small for this size"), and a fill lying on another fill with nearly the same row direction
  ("Turn the rows 45°").
- Comments on the canvas (PLAN.md D-95): the Comment tool (Shift+N) pins a note anywhere or on an
  object, where it follows the object. Pins are never sewn, exported or shown in Final look; a
  Comments list in the status bar jumps to each one, filters open and resolved ones and hides the
  pins. The AI assistant reads your pins and can answer with its own.

### Changed
- New designs sew same-colour objects in one colour block when nothing sewn between them overlaps
  (PLAN.md D-94, defaults version 6): fewer colour changes and trims (a badge: 3 → 2 changes,
  10 → 6 trims). Design ▸ "Sew exactly as listed" keeps your own order; existing designs keep theirs.
- New lettering typed below the default font's size range starts in Kasnak Small, which stays
  legible down to 4 mm.
- Machine files with cuts (VP3) no longer show a line after each cut in the preview.
- New designs no longer sew fill hidden under objects sewn later (PLAN.md D-93, defaults version 6),
  whether drawn, imported, made by the assistant or by image to design; shading and two-colour
  blends stay whole. On a hand-drawn illustration the area over 6 layers went from 678 mm² to none,
  with 20 % fewer stitches. Existing designs sew as before until you update them to the current
  defaults; the properties switch keeps a single object whole.
- The Pfaff Creative 1.5 lists its real hoops: the 240 × 150 Master Hoop that comes with it, and the
  150 × 150 and 80 × 80 hoops sold separately. The old 120 × 115 stays as an older size for designs
  that use it.
- Less visible travel in new designs (PLAN.md D-91, defaults version 6): travel may show at most
  2.5 mm (it was 4 mm) on stitching of any colour, hides under narrower satins, can run along lines
  still to be sewn, and image to design starts each object where the previous one ended closest.
  On busy illustrations visible travel falls by 58-74 % for 17-31 % more cuts; simple designs stay
  the same. Existing designs plan exactly as before.
- Image to design caps thread stacks at 6 layers, so the density view shows no purple (PLAN.md
  D-81; it was 7). Where a spot is still too thick, fills drop the stitches hidden under later
  objects there and locks move to the object's other end. On the test illustrations the spots at
  7 fall by 70–80 % and nothing reaches 8; where two strokes lie on each other a few 1 mm spots
  can stay at 7. Existing designs are not changed.
- Image to design keeps the picture's own colours when the colour count is limited: it finds the
  automatic colours first and merges away the ones whose loss shows least, so a goat in two
  colours is white and black instead of white and a muddy brown, and a small red on black outlives
  a second shade of brown. The automatic count drops near-identical shades but keeps colours such
  as a face's skin and white gloves (the anime test picture: 10 colours with skin, it had none).
  `kasnak digitize` now uses the automatic count by default, as the app does (`--colors auto`, or
  `--colors N`); in the app "Automatic colours" stays on and the suggested count is where the
  slider starts.
- Image to design merges thin colour slivers in logos and photos too (the long thin lines of the
  picture stay), and where three or more colours meet only one fill tucks under each spot. With
  the colour change above, the test pictures at the same size and colours have 4 mm² at 7 layers
  instead of 20, 18 % fewer bare slits and 25 % less visible travel. Existing designs are not
  changed.

## [0.6.0] — 2026-12-12

### Added
- Right click places a curve point in the Line, Satin line, Pen and Column tools, as it already did
  in Closed shape and Open shape (PLAN.md D-79): left click = corner, right click = curve, drag =
  pull a curve handle. While drawing, a right click no longer opens the canvas menu.
- "Skip hidden edge runs" in the fill settings (PLAN.md D-80): a fill leaves out its edge-run
  underlay along outlines that objects sewn later cover. Select all fills and switch it on to thin
  out the stacks of an existing design; it is also available to AI tools.
- `kasnak measure` reports a thread-layer histogram (area at 1–7 and 8+ layers, p95 / p99 / max)
  for designs and machine files.

### Changed
- Image to design keeps thread stacks thin (PLAN.md D-80): no 1 mm spot over 7 thread layers on
  the test designs (one spot of 3 mm² at 8 on a 12-colour illustration), down from peaks of 8–12.
  Fills skip the edge run under later objects; where layers still pile up, thin satins sew without
  underlay, tight satin turns are split, and fills get a lighter underlay (large fills always keep
  their underlay rows). Sewing time drops by 1–4 %. Existing designs are not changed.

## [0.5.0] — 2026-12-12

### Changed
- Every panel and popup has the same look (PLAN.md D-77): in Canvas first the properties, history
  and AI assistant panels are separate floating cards, and menus, popovers, dialogs, toasts and
  tooltips share one corner radius and shadow in every style.
- Kasnak is now licensed under the GNU Affero General Public License, version 3 or later
  (AGPL-3.0-or-later; PLAN.md D-02). It was GPL-3.0-or-later.
- The density map's readout lists the threads stitched at the spot under the pointer, in sewing
  order, next to the layer count.

### Added
- Tartan fill (PLAN.md D-78): woven-looking stripes in several threads (a sett you edit, optionally
  mirrored), one colour change per thread. Multicolour satin: 2–4 lanes across a satin column, each
  in its own thread.
- Linux: a .deb package and an AppImage for x86-64 (Ubuntu 22.04+, Debian 12+; PLAN.md D-76), built
  in a container (`apps/desktop/scripts/build-linux.sh`). The package includes the `kasnak`
  command-line tool, which also makes .kas thumbnails in Linux file managers.
- The design library remembers the designs you open or save ("Recent designs", D-73). With no
  folder added, the library shows them by itself and offers to add the folder of the newest one in
  one click.
- Plans: optional Kasnak accounts with sync and share links (docs/cloud.md, D-74), a contributor
  todo list for sending designs to Brother / Baby Lock machines
  (docs/contributing/machine-sending.md, D-75), Linux, Mac and iPad builds (D-76).

## [0.4.3] — 2026-12-12

### Changed
- The current thread swatch stays visible at the bottom of the tool bar; the tools scroll above it
  without a visible scrollbar (PLAN.md D-72).
- Slim scrollbars everywhere, without arrow buttons.
- The design library looks like the other floating panels in the canvas-first style.

### Fixed
- Cards in the sewing order stuck out of their colour blocks when the strip scrolled sideways.

## [0.4.2] — 2026-12-12

### Changed
- Kasnak draws its own title bar on Windows (PLAN.md D-71): the design tabs sit in the window's top
  row like a browser's, with minimize, maximize and close at the right; drag the empty part to move
  the window, double-click it to maximize.

### Added
- Right-click a design tab ▸ "Open containing folder" shows the file in Explorer.

## [0.4.1] — 2026-12-12

### Changed
- The installer updates an installed Kasnak in place (PLAN.md D-70): no "uninstall first" and no
  setup pages, just Windows' permission prompt and a progress bar, then Kasnak opens again in the
  new version. If Kasnak is open, it asks before closing it. A first install still shows every page.

## [0.4.0] — 2026-12-12

### Changed
- A new look for the whole interface (PLAN.md D-69), in three styles you choose in Settings ▸
  Style: **Canvas first** (the default: floating panels and the most room for your design, the
  menus behind the Kasnak button), **Guided** (a labelled tab for each kind of tool, larger
  controls, a warm look) and **Studio** (docked panels, the full menu bar and dense controls for
  long sessions; best in dark). Light and dark work with every style. Every function is in every
  style; the function panel still opens beside the properties panel, over the canvas.
- Large touch targets are 44 px now. The marks for stitch angles and envelopes are teal.

## [0.3.1] — 2026-12-12

### Added
- Updates without the setup wizard (PLAN.md D-68): Help ▸ Check for updates, and a quiet check
  once a day when Kasnak starts (Settings can turn it off). "Update now" downloads the new
  version, checks that it is signed by Kasnak, closes Kasnak, shows a progress bar and opens
  Kasnak again. Windows asks for permission once. It waits until your designs are saved.

## [0.3.0] — 2026-12-12

Wave Z (PLAN.md D-66, D-67): lessons from comparing Kasnak with the new open-source app Zigzag,
built our own way, and a head-to-head benchmark (docs/quality/reference-metrics.md §14).

### Added
- Issues list: each problem in one row with its fixes (the usual one first); pointing at it
  lights up the object and the stitches at fault; "Go through the issues" steps through them one
  by one with the view zoomed to the place; a fix that doesn't help is taken back; "Fix all" as
  one undo step; hide issues you want to keep (saved with the design); "Fix by hand" opens Edit
  points with the faulty needle points selected.
- New checks: stitches too short or too long for the machine, pieces too short for the trimmer,
  jumps left untrimmed, needle drops piling up, satin too narrow, fills too small or too narrow,
  letters too small, too close to the hoop edge, gaps too narrow between stitched areas.
  Where each check draws the line can be set per machine ("Checks" in the machine editor) and
  travels with `.kasmachine` files.
- Connect gaps slider in the sewing order: shows how many trims it saves while you drag.
- Quicker to sew (Arrange menu): fewer threads, no tiny details, fewer trims, threads sewn
  together, with totals before and after.
- Test swatches (Arrange menu): copies of an object with one setting stepped, each labelled,
  to sew out and compare on the real fabric.
- Satin: lean, straight zig-zag, S-stitch and open zig-zag tops.
- Smart guides while drawing and editing (Ctrl+U): snap to anchors, centres, crossings,
  outlines, 45° and alignment, with a label. Pen point tools: add, delete and convert points;
  join two lines with the pen.
- 7 new built-in fonts (17 in all), including 4 single-line fonts for running-stitch lettering.
- German, Spanish and French (beta, machine-translated), loaded only when chosen.
- Pfaff creative icon 2 machine profile with its four hoops.
- `kasnak measure`, `kasnak census` and `kasnak check` on the command line.
- AI assistant and MCP: `review_design`, `measure_stitching`, `get_cuts`, `simplify_design`,
  `make_swatches`, `hide_issue`, `set_check_limits` and all-or-nothing `batch`; unknown
  arguments are refused instead of ignored; short answers with `terse`.

### Changed
- Generation defaults v5 for new designs (D-67): no thread is left lying as an uncut jump;
  travel runs hide under later stitching or inside the part about to be sewn, otherwise they are
  locked or cut; lettering imported as outlines from an SVG sews letter by letter like Kasnak's
  own lettering; SVG strokes up to 12 mm keep their full width. Designs made earlier sew exactly
  as before until you choose "Update to current defaults".

### Fixed
- Hidden issues were dropped when a design was copied by the AI tools.

## [0.2.0] — 2026-10-27

New workspace layout, from the owner's first test of 0.1.0.

### Changed
- Right panel: only the stitch settings stay there, in named groups that fold open and shut and
  are remembered. Style menu and guide toggle in the panel header; the panel can be hidden
  (Shift+P).
- Function panel: the settings of design functions open over the canvas, attached to the right
  panel; the design area never moves and stays clickable. Collapse to a tab and reopen (Shift+Y).
  In it: linked copies (mirror / wreath / array), motif from a line, envelope, styles, element
  library, add frame, monogram designer, save element, outline / divide / simplify / fill holes /
  step and repeat, image to embroidery, hooping, name list, font converter.
- Decorating from a bar above the selected object; position and size in the bar under the canvas;
  trims, stops, entry / exit and pins in the sewing-order strip.
- Windows installer installs for all users in `C:\Program Files\Kasnak` (one permission prompt).

### Added
- Help ▸ About with the version, build date and commit.

### Fixed
- Making mirror / wreath copies shows their settings at once and keeps the original selected.
- The side panel no longer jumps to the top after an action; buttons keep their layout.
- Undo labels of styles and "convert text to objects" in Turkish.

## [0.1.0] — 2026-10-17 … 2026-10-25

### Added
- Waves K1–K5 of the tools catalogue (257 of 293 tools): everyday editing and arranging, stitch
  quality and stitch types, production and reports, lettering with 10 fonts and the Outline stitch,
  team names, multi-hooping, linked copies, motifs and patterned fills, lace, original ornaments,
  frames and monograms, AI assistant and MCP tools.
- First working build (2026-10-17):
  - Rust engine: geometry, all stitch generators (run/bean, satin with automatic or fixed
    angle, tatami, contour/spiral, applique, manual), underlay, pull compensation, planning with
    lock stitches, travel/jump/trim and auto-sequence, validation and statistics.
  - Machine formats DST, VP3 (with thread cuts), PES/PEC, JEF, EXP; CIEDE2000 thread matching;
    EMB preview and metadata (design data is never read).
  - `.kas` design files with metadata, 512 px thumbnail, tracing-image assets and migrations.
  - SVG import, image to embroidery (satin line art, layering, click-to-digitize), built-in
    lettering fonts and system fonts.
  - Desktop app (Tauri 2): tabs, tracing image, product preview, AI assistant, MCP server,
    Explorer thumbnails, autosave and crash recovery, NSIS installer.
  - Kasnak Web (WASM): the same editor in the browser, tabs, WebMCP, offline PWA.
  - `kasnak` command-line tool and `kasnak-mcp` server.

### Changed
- Stitch density is measured the industry way (D-33): about twice the thread per area of
  the first prototype, matching a professional reference design.
