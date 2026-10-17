# `kasnak` command-line tool

Code: `crates/kasnak-cli` (binary `kasnak`). Owner: engine team.

```
kasnak [--quiet] <command> [options]
```

Output formats are chosen by the **file extension**: `.vp3 .dst .pes .jef .exp` (machine files),
`.kas` (Kasnak design), `.png` (preview image). Inputs: `.kas`, `.svg` and the machine formats
(detected by content and extension). `.emb` files are refused with a message explaining
how to export them from the vendor software (their design data is encrypted). Every command has `--help`.

## Commands

### `convert <in> <out> [--machine ID]`
Convert a machine file to another format. Machine → machine conversion reads and writes the
stitches directly (no re-planning). The writer uses `--machine`, or the first built-in machine
for the output format (e.g. `generic-dst` for `.dst`). An output ending in `.kas` or `.png`
imports the file into a design first.

```
kasnak convert flower.dst flower.vp3
kasnak convert flower.pes flower.kas
```

### `stitch <in.svg|in.kas|machine file> -o <out> [--width MM] [--machine ID] [--fabric ID] [--hoop ID]`
Generate stitches and write the result. `--width` scales the design to that width (SVG: at
import; `.kas` / machine files: by scaling every object about the design centre).

Machine selection for machine-file outputs: `--machine` if given; otherwise the design's
machine (from a `.kas` file, default `generic-vp3`) if it supports the output format; otherwise
the first built-in machine for that format. The summary names the machine used.

```
kasnak stitch logo.svg -o logo.pes --width 80 --fabric knit
kasnak stitch design.kas -o design.dst
```

### `preview <in> -o out.png [--size PX] [--flat] [--jumps]`
Render a `.kas`, `.svg` or machine file. `--size` is the maximum width/height (default 800),
`--flat` draws colored lines instead of the realistic thread look, `--jumps` draws jumps.

### `digitize <image> -o <out> [--width MM] [--colors N] [--detail X] [--keep-background] [--outlines]`
Auto-digitize a PNG / JPEG / WebP / BMP image (default width 80 mm, 6 colors, detail 0.5).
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
time, the threads and all validation findings (see `docs/engine/engine.md` §7). `--json`
prints `{ file, kind, title, machine, machine_name, hoop, defaults_version, size_mm, bounds, stats, threads,
warnings }` using the engine's JSON shapes (`stats` has the stitch, jump, trim, color-change and
stop counts and the time estimate). Opening a machine file uses its label (or file name) as the
title.
Machine / fabric / hoop options validate the design against another setup (e.g. hoop size).

### `thumbnail <in> <out.png> [size]`
Write a PNG thumbnail of at most `size` × `size` pixels (default 256), following the
freedesktop thumbnailer contract (input path, output path, size); the Linux `.thumbnailer`
entry of the desktop app calls it. For `.kas` files the image stored in the file
(`thumbnail.jpg`, else `preview.png`) is scaled
without generating stitches; other files, and `.kas` files without a stored image, are rendered.
Exits with 1 on failure.

### `list machines|fabrics|formats|fonts|charts`
List built-in machine profiles (with hoops), fabric profiles, file formats, fonts and thread
charts.

## Output

After writing, commands print `Wrote <file> (<kind>)`, a one-line summary (stitches, colors,
trims, size, time) and the validation findings: errors go to stderr as
`  error [code]: message`, warnings and notes to stdout. `--quiet` prints only errors.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success (the output may still have validation warnings or errors, which are printed). |
| 1 | Failure: unreadable / unsupported input, unknown machine / fabric / hoop, a design without stitches, a feature not available in this build, write errors. The message starts with `error:`. |
| 2 | Invalid command line (unknown command or option, missing argument). |

## Examples

```
kasnak list machines
kasnak info flower.dst
kasnak info design.kas --json --hoop 100x100
kasnak preview design.kas -o design.png --size 400 --flat
kasnak digitize logo.png -o logo.jef --width 60 --colors 4
```
