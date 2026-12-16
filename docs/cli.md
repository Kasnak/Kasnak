# `kasnak` command-line tool

Code: `crates/kasnak-cli` (binary `kasnak`). Owner: engine team.

```
kasnak [--quiet] <command> [options]
```

Output formats are chosen by the **file extension**: `.vp3 .dst .pes .jef .exp` (machine files),
`.kas` (Kasnak design), `.png` (preview image); `report` writes `.pdf`, `vector` writes `.svg` /
`.dxf`. Inputs: `.kas`, `.svg`, `.pdf` / `.ai` / `.dxf` artwork and the machine formats
(detected by content and extension). `.emb` files are refused with a message explaining
how to export them from the vendor software (their design data is encrypted). Every command has `--help`.

## Commands

### `convert <in> <out> [--machine ID] [--min-stitch MM] [--merge-colors] [--chart ID] [--lenient]`
Convert a machine file or a `.kas` design to another format (the engine's batch-conversion
helper `convert_file`, LB-03). Machine → machine conversion reads and writes the stitches
directly (no re-planning); a `.kas` design is generated and planned for the target machine.
The writer uses `--machine`, or the first built-in machine for the output format (e.g.
`generic-dst` for `.dst`). An output ending in `.kas` or `.png` imports the file into a design
first.

Machine-file import options (IO-07): `--min-stitch MM` drops shorter stitches,
`--merge-colors` merges consecutive blocks of the same colour (and stops), `--chart ID` maps
the colours to a built-in thread chart (`kasnak list charts`), `--lenient` reads past
recoverable damage.

```
kasnak convert flower.dst flower.vp3
kasnak convert flower.pes flower.kas
```

### `stitch <in.svg|in.kas|machine file> -o <out> [--width MM] [--machine ID] [--fabric ID] [--hoop ID] [--colorway N]`
Generate stitches and write the result. `--width` scales the design to that width (SVG: at
import; `.kas` / machine files: by scaling every object about the design centre).
`--colorway N` writes colorway N of a `.kas` design (machine files and `.png`: same stitches,
the colorway's threads; 1 = the first alternative colorway, 0 = the main palette, the
default; an index the design does not have is an error). `digitize`, `text` and `info` accept
it too.

Machine selection for machine-file outputs: `--machine` if given; otherwise the design's
machine (from a `.kas` file, default `generic-vp3`) if it supports the output format; otherwise
the first built-in machine for that format. The summary names the machine used.

```
kasnak stitch logo.svg -o logo.pes --width 80 --fabric knit
kasnak stitch design.kas -o design.dst
```

### `preview <in> -o out.png [--size PX] [--flat] [--jumps] [--colorway N]`
Render a `.kas`, `.svg` or machine file. `--size` is the maximum width/height (default 800),
`--flat` draws colored lines instead of the realistic thread look, `--jumps` draws jumps,
`--colorway N` renders colorway N of a `.kas` design (0 = main palette).

### `report <in> -o out.pdf [--kind worksheet|approval|placement] [--colorway N] [--page a4|letter] [--units mm|inch] [--language en|tr] [--company NAME] [--logo FILE] [--customer NAME] [--notes TEXT] [--mockup FILE]`
Print a PDF report (D-50): the production worksheet (OU-04, default), the customer approval
sheet (OU-05; `--mockup` adds a product picture) or the true-size placement print (OU-07).
`--logo` / `--mockup` are PNG or JPEG files.

```
kasnak report design.kas -o sheet.pdf --company "Atölye" --logo logo.png --language tr
kasnak report design.kas -o place.pdf --kind placement --page letter --units inch
```

### `vector <in> -o out.svg|out.dxf [--content outlines|stitches|applique-pieces] [--mirror] [--colorway N]`
Export object outlines (OU-11), the stitch lines or the appliqué cut pieces (AP-05) as SVG
(true size, mm) or DXF R12, chosen by the output extension. `--mirror` flips horizontally
(cutting from the back of the fabric).

### `digitize <image> -o <out> [--width MM | --height MM] [--style S] [--colors auto|N] [--detail X] [--portrait-detail 1-5] [--keep-background] [--outlines]`
Auto-digitize a PNG / JPEG / WebP / BMP image (default width 80 mm, detail 0.5). `--colors auto`
(the default, as in the app) takes the picture's own colour count, up to 12; `--colors N` keeps at
most N of the picture's colours (`docs/engine/auto-digitize.md`, stage 6). `--height` sizes the
design by its height instead. `--style auto|logo|illustration|photo|portrait` (default `auto`):
`portrait` makes a faceless portrait of the people in a photo, 90 mm tall unless `--width` or
`--height` is given (`docs/engine/auto-digitize.md`, "Portrait (faceless)"). `--portrait-detail 1-5`
(portrait only, default 3): 1 silhouettes only, 2 adds glasses and full beards, 3 adds moustaches,
goatees and detail lines, 4–5 more detail lines and smaller accessories; the face never gets eyes,
a nose or a mouth.
Also accepts `--machine`, `--fabric`, `--hoop`.

### `text "<text>" -o <out> [--height MM] [--font NAME] [--stitch auto|satin|fill|run]`
Create lettering, centred on the hoop centre (origin); the text becomes the design title (the
label stored by DST / PES). `\n` in the text starts a new line. `--font` is a built-in font name
(default `kasnak-sans`, see `kasnak list fonts`) or an installed system font family.
Also accepts `--machine`, `--fabric`, `--hoop`.

```
kasnak text "Ayşe\nKasnak" -o name.vp3 --height 15
```

### `info <file> [--json] [--machine ID] [--fabric ID] [--hoop ID]`
Print size, object / stitch / jump / trim / color-change / stop counts, the estimated sewing
time, the threads, the estimated thread usage per thread (top and bobbin metres, CO-13,
`docs/engine/engine.md` §6b) and all validation findings (§7). `--json`
prints `{ file, kind, title, machine, machine_name, hoop, defaults_version, size_mm, bounds, stats, threads,
warnings }` using the engine's JSON shapes (`stats` has the stitch, jump, trim, color-change and
stop counts, the time estimate and `thread_usage`). Opening a machine file uses its label (or file name) as the
title.
Machine / fabric / hoop options validate the design against another setup (e.g. hoop size).

### `check <file> [--machine ID | --machine-file PATH]`
Pre-flight check of a design or machine file for a machine (D-66): prints
`<file>: checked for <brand> <model>` and every validation finding (`error`, `warning` or `note`,
hidden ones marked `(hidden)`), then a count. `--machine` checks for a built-in machine
(default: the design's machine); `--machine-file` for a machine exported from Kasnak
(`.kasmachine`) with its check limits. Exits with **1** when an error or warning that is not hidden
remains (notes and hidden issues do not count), else 0.

### `measure <file> [--machine ID] [--design src.svg|src.kas] [--json]`
Measure the stitch stream of a machine file (`.vp3 .dst .pes .jef .exp` from any program), a
`.kas` design or an `.svg` drawing the same way for every program (`crates/kasnak-measure`,
definitions in `docs/quality/benchmark-method.md`): size, needle drops, colour changes and
stops, cuts (and cuts at block ends), jumps, connectors inside colour blocks (cut + move, locked
move, uncut jump, with length ranges), locks at connectors and cuts, visible travel, stitch
lengths (p10 / p50 / p90), stitches under 0.4 mm and over 12 mm (and over the machine's longest
stitch with `--machine`), density peaks per mm², satin piles, satin spacing by width, fill row
spacing, the home-machine sewing time and the reason for every cut. Designs (`.kas`, `.svg`)
and `--design` add the shape-aware numbers: separate pieces, needle points outside the
outlines, bare cloth inside fills. With `--design` the machine file is moved so its needle drops
are centred on Kasnak's own stitching of that design (the shift is printed). `--json` prints
`{ file, kind, machine, design, design_shift_mm, metrics, cuts }`.

```
kasnak measure logo.vp3 --design logo.svg --machine generic-vp3
```

### `census [--fonts all|NAME[,NAME…]] [--sizes 8,15] [--chars TEXT] [--json]`
Lettering census for font work: sets every letter and digit (`A–Z a–z 0–9 Ç Ğ İ Ö Ş Ü ç ğ ı ö ş ü`,
or the characters of `--chars`, that the font covers) of each built-in font alone at each cap height with the `text` defaults
and counts per font: letters with needle points outside the letter, extra cuts (beyond one per
separate piece), visible travel, bare cloth, stitches under 0.4 mm and satin piled 3 deep, and
the clean-letter rate. Deterministic; `--json` lists every letter.

### `thumbnail <in> <out.png> [size]`
Write a PNG thumbnail of at most `size` × `size` pixels (default 256), following the
freedesktop thumbnailer contract (input path, output path, size); the Linux `.thumbnailer`
entry of the desktop app calls it. For `.kas` files the image stored in the file
(`thumbnail.jpg`, else `preview.png`) is scaled
without generating stitches; other files, and `.kas` files without a stored image, are rendered.
Exits with 1 on failure.

### `list machines|fabrics|formats|fonts|charts`
List built-in machine profiles (with hoops), fabric profiles, file formats, fonts and thread
charts. Machines are listed by brand (the generic profiles first) with each model's id, class,
formats, needles and hoops; `kasnak list machines brother` shows only those whose brand, model, id
or class contains the text.

## Output

After writing, commands print `Wrote <file> (<kind>)`, a one-line summary (stitches, colors,
trims, size, time) and the validation findings: errors go to stderr as
`  error [code]: message`, warnings and notes to stdout. `--quiet` prints only errors.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success (the output may still have validation warnings or errors, which are printed). `check`: no open error or warning. |
| 1 | Failure: unreadable / unsupported input, unknown machine / fabric / hoop, a design without stitches, a feature not available in this build, write errors. The message starts with `error:`. `check`: also when an error or warning is open. |
| 2 | Invalid command line (unknown command or option, missing argument). |

## Examples

```
kasnak list machines
kasnak info flower.dst
kasnak info design.kas --json --hoop 100x100
kasnak preview design.kas -o design.png --size 400 --flat
kasnak digitize logo.png -o logo.jef --width 60 --colors 4
kasnak digitize family.jpg -o family.pes --style portrait
kasnak digitize me.jpg -o me.pes --style portrait --portrait-detail 2
```
