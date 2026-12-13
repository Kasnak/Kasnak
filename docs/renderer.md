# @kasnak/renderer

WebGL2 stitch renderer used by the desktop app and Kasnak Web: draws the planned stitch stream in
**flat** (coloured lines) or **realistic** (thread-like) mode, with a selection overlay, jump
display and the sewing simulation (fractional `progress`, loose jump threads, needle marker,
recent-stitch highlight; PLAN.md D-41). Falls back to Canvas2D (flat only) when WebGL2 is not
available. No runtime dependencies; raw WebGL2.

Contract: `docs/contracts.md` → "@kasnak/renderer" and "Front-end binary stitch buffer".

## 1. How the app drives it

```ts
import { createStitchRenderer, fitView, patternBounds } from '@kasnak/renderer';

const r = createStitchRenderer(canvas);          // never throws; r.backend = 'webgl2' | 'canvas2d' | 'none'
new ResizeObserver(() => {
  const { width, height } = canvas.getBoundingClientRect();
  r.resize(width, height, window.devicePixelRatio);
  r.requestRender();
}).observe(canvas);

r.setPattern(pattern.buffer, pattern.threads.map((t) => t.color)); // once per new PatternData
r.setView(fitView(patternBounds(pattern.buffer), width, height));   // "zoom to fit"
r.setOptions({ mode: 'realistic', showJumps: false, background: '#f4f1ea' });
r.requestRender();                                // or r.render() for an immediate frame
// on unmount: r.dispose()
```

- **Render on demand.** Nothing draws by itself (except after a WebGL context restore). After any
  `set*`/`resize`, call `render()` (synchronous) or `requestRender()` (coalesced to one
  `requestAnimationFrame`; many calls per frame cost one render). Pan/zoom: `setView` +
  `requestRender` per pointer event.
- **Canvas size.** The renderer sets `canvas.width/height` (device pixels, clamped to the GPU's
  max viewport) but never the CSS size; size the element with CSS and pass its CSS size and
  `devicePixelRatio` to `resize`.
- **Simulator.** `setOptions({ progress })` draws the first `progress` commands; fractional values
  animate the current stitch; `progress: undefined` draws everything. Add
  `setOptions({ simulation: {...} })` for loose jump threads, needle marker and recent stitches.
  No re-upload, O(log n) per frame — animate it freely. See §8.
- **Selection.** `setOverlay(objectBuffer, '#ff7a1a')` draws one object's stitches on top
  (glow + highlight colour; shaded in realistic mode). `setOverlay(null, …)` clears. `dimmed: true`
  fades the main pattern (e.g. while editing). Overlay ignores `progress` and `dimmed`.
- **Coordinates** for hit testing / SVG overlays: `worldToScreen`, `screenToWorld`, `zoomAt`
  (wheel zoom around the cursor), `panBy` — the same mapping as the contract:
  `screenX = (x - centerX) * zoom + cssWidth / 2` (world mm, Y down, zoom = CSS px per mm).
- **React StrictMode** is fine: `dispose()` frees GL objects but keeps the context, so a second
  `createStitchRenderer(sameCanvas)` works.
- **Web lite** (flat only): just never set `mode: 'realistic'`; Canvas2D also ignores it.
- **jsdom / tests:** without any canvas context the factory returns an inert renderer
  (`backend: 'none'`) that still reports `commandCount`.

## 2. Module layout

| File | Role (pure = unit-tested in Node) |
|---|---|
| `src/types.ts` | Contract types + additions (`KasnakStitchRenderer`, `ExtendedRenderOptions`, …) |
| `src/buffer.ts` | pure: decode (fast aligned path + DataView path), counts, bounds, needle position, `encodeStitchBuffer` |
| `src/segments.ts` | pure: command stream → stitch / jump / loose-thread segments, runs, progress → instances, GPU packing |
| `src/simulation.ts` | pure: needle state, simulator events, colour-block ranges (cached lookup tables) |
| `src/markers.ts` | pure: display-filter layers — needle points, function markers (trim / stop / colour change), outline packing (§9) |
| `src/color.ts` | pure: hex parsing, per-block palette with fallbacks |
| `src/style.ts` | pure: per-frame style (widths, fades, alphas) written into a reused object; option merging |
| `src/spread.ts` | pure: final-product spread — thread spacing per stitch, band / thread widths, GLSL decoder (§11) |
| `src/view.ts` | pure: view math (`fitView`, `zoomAt`, `panBy`, `worldToScreen`, `screenToWorld`) |
| `src/gl/shaders.ts` | GLSL ES 3.00 sources |
| `src/gl/webgl2.ts` | thin GL glue: programs, VAOs, uploads, draw calls, context loss |
| `src/canvas2d.ts` | Canvas2D fallback + inert renderer |
| `demo/` | visual test bench (`pnpm --filter @kasnak/renderer exec vite demo --port 5181`) |

## 3. Segment rules

The decoder reads 12-byte commands `[f32 x, f32 y, u32 kind | block << 8]` (trailing partial
bytes ignored; 24-bit block index). The builder tracks the needle ("pen"):

| Command | Effect |
|---|---|
| stitch (0) | If the thread is connected (previous needle command was a stitch/jump in the **same block**, no trim/colour change/end since): **stitch segment** pen → here. Otherwise a **travel** segment (jump layer). Then connected. |
| jump (1) | **Jump segment** pen → here. Disconnects only if it enters another block. |
| trim (2) | Disconnects (next needle move is travel). Coordinates ignored (= current position). |
| colour change (3) | Disconnects. Subsequent commands carry the next block. |
| stop (4) | Nothing (pause, same thread). |
| end (5) | Disconnects and forgets the pen. |
| other kinds | Ignored. Non-finite coordinates forget the pen. |

Zero-length segments are dropped. So "stitch after jump" connects from the jump target (as the
contract requires), while "trim → jump → stitch elsewhere" never draws thread. Each segment stores
the index of the command that completes it (ascending), so `progress = n` maps to an instance
count by binary search. Each segment also stores a **run** number that grows at every interruption
(jump, travel, trim, colour change, end) — used for shadows (§4.2).

**Loose threads (simulation).** A run of consecutive jumps made while the thread is attached (no
trim / colour change / end since the last stitch, same block) becomes one *loose* segment from the
last penetration to the last jump target, with the command that *cuts* it: the next trim, colour
change, stop or end, or a block change (cut = index − 1). Jump runs after a cut carry no thread and
produce nothing. Both the loose segments' command indices and their cut indices are
non-decreasing, so the threads visible at any progress form one contiguous instance range
(property-tested against brute force).

## 4. Rendering

**Instancing.** One instance per segment: `f32 x0,y0,x1,y1 | u8 rgba | f32 run` (24 bytes),
uploaded once per `setPattern` / `setOverlay` (`STATIC_DRAW`). A static 8-vertex corner buffer
holds two quads (shadow, thread) and a 12-index buffer; flat draws use only the thread quad
(6 indices), realistic draws both. The vertex shader stretches the quad along the segment, padded
by half the thread width + 1 px AA margin, so the fragment shader can compute the exact distance to
the segment: capsule shape (round ends) and analytic anti-aliasing, no MSAA.

Per frame: stitches (realistic shadows share the call), jumps, and with the simulation on loose
threads (realistic: shadow + thread), recent-stitch glow and the needle quad; then overlay glow +
core — at most 8 draw calls (13 with every display filter of §9 on). No allocations and no uploads in `render()`: the partial last segment
is a uniform (`u_partialIndex` / `u_partialEnd` = needle position), and sub-ranges (loose threads
still attached, last N stitches) re-point the instance attributes of a VAO (`vertexAttribPointer`
offset), which is state, not an upload.

Widths: thread = `threadWidthMm` (default 0.4 mm) × zoom × dpr, never below 1 device px. Jumps:
1.2 CSS px, dashed 5/3 CSS px, thread colour tinted 35 % towards a grey that contrasts with the
background (dark grey on light/transparent, light grey on dark). Overlay: 1.15 × thread width
+ 0.5 px, plus a 4 CSS px glow at 35 % opacity. `dimmed`: main pattern at 28 % opacity. Flat threads always use the real thread width × zoom; with
`flatShading` they also get a round-thread shading (§9.3).

### 4.1 Flat mode
Solid capsule per stitch in the thread colour (premultiplied alpha, `ONE, ONE_MINUS_SRC_ALPHA`).

### 4.2 Realistic mode
Fragment model (constants in `THREAD_FS`):
- **Diffuse:** wrapped Lambert on the cylinder cross-section normal, light nearly overhead → bright
  crown, darker rims (the grooves between threads). Caps use a hemisphere normal (thread diving
  into the fabric).
- **Fibre sheen (Kajiya-Kay style):** `pow(sin(T, H), 24)` with `H` from a lower top-left light —
  stitches across the light shine, stitches towards it stay matte. This is the main realism cue
  at normal zoom (satin rings show bright and matte quadrants).
- **Tight highlight** centred on the crown, scaled by `pow(sin(T, H), 48)`. Centred on purpose:
  in dense satin each stitch half-covers its neighbour, and an off-centre highlight would vanish
  on one side of a column depending on the sewing direction.
- **Twist** (when a ply is ≥ ~6 px): 2 plies, 1.5 mm pitch; helical grooves, ply bulges that tilt
  the normal, fibre tangents tilted by the twist angle (diagonal glints), faint fibre striations.
- **Penetration ends** darkened (AO over ~0.3 mm), ±6 % per-stitch brightness variation.
- **Zoom fade:** `detail = smoothstep(1.5, 7, thread px)` blends from the cross-section average
  (`colour·0.93 + directional sheen`) to the full model; `textureDetail = smoothstep(6, 14, px)`
  fades the twist. During tuning the same satin varied by about 4 % in brightness between 3 and
  16 px/mm.
- **Drop shadow:** each instance first draws a soft black capsule offset (0.05, 0.08) mm, blur
  0.1 mm, 35 % × detail. A depth buffer keeps a run's shadow off its own stitches: thread depth
  `1 − (run+1)·step`, shadow half a step farther, `LEQUAL`. Result: objects shadow the fabric and
  earlier objects, but stitches within one satin/fill never shadow each other (that produced
  sewing-direction-dependent dark bands). ≤ 16000 depth levels (16-bit safe); more runs share.
- Colour: thread colour decoded with γ 2.2 and re-encoded with γ 2.0 (slightly richer, offsets the
  white-ish sheen).

### 4.3 Context loss
`webglcontextlost` → `preventDefault`, all handles dropped, rendering becomes a no-op
(`contextLost: true`). `webglcontextrestored` → programs and buffers rebuilt from the CPU copies
of the instance data, then one `render()`. Verified in Chrome with `WEBGL_lose_context`.
If the realistic program fails to compile, realistic mode falls back to flat (logged).

### 4.4 Simulation visuals
- **Partial stitch:** the instance completed by command `floor(progress)` ends at the needle,
  interpolated from the previous needle position; works in flat, realistic and Canvas2D.
- **Loose threads:** 0.7 × thread width (≥ 1 device px) in the block colour. Realistic: a soft
  offset shadow, round-thread shading and a parabolic sag (≤ 1.2 mm, ≤ 6 % of the length, towards
  +y on screen). Flat: straight line. While a jump run is in progress the thread ends at the needle.
- **Needle marker:** an open-toe presser-foot ring (radius 3 mm × zoom, clamped to 9–26 CSS px)
  with a translucent foot, soft drop shadow and a metallic needle dot (0.35 mm × zoom, 2.2–4.5 CSS
  px); ink and halo adapt to the background (dark on light/transparent, light on dark).
- **Recent stitches:** the last N stitch instances (including the partial one) get a glow in
  `recentColor` that fades linearly with age (newest strongest), drawn on top as a "comet tail".

## 5. Performance

Measured in the demo (Chromium, this dev machine's GPU, 466×733 canvas, 301,320 stitches,
synchronous `render()` + 1-pixel `readPixels`, i.e. CPU + GPU + flush):

| View | Flat | Realistic |
|---|---|---|
| Whole design (0.38 px/mm) | 6.2 ms | 9.0 ms |
| Zoom 10 px/mm | 3.7 ms | 5.7 ms |

Simulation (300,840 stitches, 1024×648 canvas, progress at 60 %, recent 50, needle on, playing
with a new fractional progress every frame): `render()` CPU time 0.03–0.07 ms per frame —
independent of the stitch count; synchronous frame time 0.8–5.5 ms (realistic and flat). The
needle lookup is O(1) via tables built once per pattern (lazily, ~8 bytes per command).

`setPattern` for 300k commands (decode, segments, pack, upload): ~50 ms. GPU memory: 24 bytes per
segment (~7 MB at 300k) plus a CPU copy for context restore. Larger canvases cost more fragment
work; realistic mode costs ~1.5× flat. Not measured on a "mid-range" reference GPU — QA should
confirm 60 fps at 1920×1080 on such hardware (Benchmark loop checkbox in the demo).

## 6. Additions to the contract (all exports from `src/index.ts`)

- `createStitchRenderer(canvas, { preferBackend?: 'webgl2' | 'canvas2d' })` returns
  `KasnakStitchRenderer` (= `StitchRenderer` + `backend`, `stitchCount`, `contextLost`,
  `requestRender()`, `setOptions` also accepts `threadWidthMm`).
- `setPattern`/`setOverlay`/`decodeStitchBuffer` also accept an `ArrayBufferView` (e.g. a view
  into WASM memory, any alignment).
- Buffer helpers: `encodeStitchBuffer`, `commandCountOf`, `countCommands`, `countStitches`,
  `patternBounds(data, { includeJumps?, progress? })`, `needlePosition(data, progress?)`,
  `clampProgress`, `CMD_*` constants, `BYTES_PER_COMMAND`.
- Segments: `buildSegments`, `instanceCountAtProgress`.
- View: `fitView`, `zoomAt`, `panBy`, `worldToScreen`, `screenToWorld`, `isValidView`.
- Misc: `parseHexColor`, `DEFAULT_THREAD_WIDTH_MM`.
- Simulation (§8): fractional `progress`, `setOptions({ simulation })`, `needleState`,
  `eventsBetween`, `blockRanges`, types `SimulationOptions`, `NeedleState`, `SimulationEvent`,
  `BlockRange`, `LooseThreadList`, `NEVER_CUT`; `createStitchRenderer(canvas, { preserveDrawingBuffer })`.
- Display filters and thread look (§9, waves K1/K2): options `showStitches`, `needlePoints`,
  `functionMarkers`, `flatShading`; method `setOutlines(lines | null)` with type `OutlineLine`;
  helpers `buildNeedlePoints`, `buildFunctionMarkers`, `markerCountAtProgress`, `packOutlines`,
  type `PointList`.
- Final product (§11, D-96): option `spread`; helpers `spreadOf`, `coreWidth`, `bandWidth`,
  `SPREAD_FACTOR`, `CORE_FACTOR`, `SPREAD_OPEN_MM`.

## 7. Limits and known gaps

- Thread colours are opaque (alpha in thread colours ignored); background and overlay colours may
  carry alpha (`#rrggbbaa`).
- Realistic look is a stylised model: no fabric texture (background is a flat colour by
  contract), no thread compression/pull, metallic threads look like rayon.
- Canvas2D fallback: flat only, strokes per colour run; slower than WebGL2 at 300k stitches.
- Shadows are per run, so two overlapping objects sewn without any trim/jump/colour change between
  them do not shadow each other.
- Loose jump threads are drawn on top of all stitches (in reality later stitches may cover them).
- The renderer does not know machine timing: the UI maps time to progress (engine time model,
  `stats.estimated_seconds`) and passes fractional progress.

## 8. Sewing simulation API (PLAN.md D-41)

### Progress convention
`progress = n + f` (0 ≤ f < 1): commands `0 … n−1` are done, command `n` is `f` of the way. Needle
moves (stitch / jump) are interpolated from the previous needle position; instantaneous commands
(trim, colour change, stop, end) count as happened once `floor(progress) > index`.
`undefined` = everything; values ≤ 0 = nothing. Integer progress behaves exactly as before.

### Renderer options
```ts
renderer.setOptions({
  progress: 1234.37,                 // command 1234 drawn 37 % of the way
  simulation: {                      // null / undefined = off; replaced as a whole, not merged
    untrimmedJumps: true,            // default true: loose jump threads until trim / colour change / stop
    needle: true,                    // default true: presser-foot + needle marker
    recent: 30,                      // default 0: glow on the last N stitches (max 5000)
    recentColor: '#ffb000',          // default '#ffb000'
  },
});
renderer.render();                   // per animation frame while playing
```

### Helpers (pure; pass the decoded object for O(1) repeated calls)
```ts
const decoded = decodeStitchBuffer(pattern.buffer);   // once per pattern

needleState(decoded, progress?): NeedleState | null
// { x, y,            needle position in mm (interpolated during a move)
//   commandIndex,    command being executed (fractional) or last executed; -1 before the first
//   kind,            CMD_* of commandIndex; -1 before the first
//   block,           colour block at the needle (thread index)
//   stitchIndex,     stitch commands completed (index < floor(progress)); the one moving is +1
//   t }              fraction of the current move (0 at rest)
// Before sewing starts the needle rests on the first position; null if there is no position.

eventsBetween(decoded, from, to): SimulationEvent[]
// Commands with index in [floor(from), floor(to)) of kind TRIM, COLOR_CHANGE, STOP, END, plus the
// first JUMP of every run of consecutive jumps. { index, kind, block, x, y } — x, y = needle.
// A colour change ends `block`; the next thread is `block + 1`. Empty when to <= from.
// Typical use per frame: events = eventsBetween(decoded, prevProgress, progress) -> pause / pop-up.

blockRanges(decoded): BlockRange[]
// [{ block, start, end (exclusive), stitches }] — contiguous command ranges per colour block,
// for a thread-coloured scrubber (width ∝ end - start, colour = thread[block]).
```
The helpers also accept a raw `ArrayBuffer`; lookup tables are cached per object identity (a
`WeakMap`), so do not mutate a buffer after passing it — pass a new one for new data.

### Video export (WebM)
`preserveDrawingBuffer` is **not** required. Render each frame and hand it to the stream in the
same task:
```ts
const stream = canvas.captureStream(0);                      // 0 = frames only on requestFrame()
const track = stream.getVideoTracks()[0] as CanvasCaptureMediaStreamTrack;
const rec = new MediaRecorder(stream, { mimeType: 'video/webm;codecs=vp9', videoBitsPerSecond: 8e6 });
rec.start();
for (let f = 0; f <= frames; f++) {
  renderer.setOptions({ progress: f === frames ? undefined : (total * f) / frames });
  renderer.render();
  track.requestFrame();                                      // same task as render()
  await new Promise((r) => setTimeout(r, 1000 / fps));       // MediaRecorder timestamps by wall clock
}
rec.stop();
```
- Set an opaque `background` for the export (transparent pixels encode as black).
- The video size is the canvas backing size (`resize(cssW, cssH, dpr)`); for a fixed export size
  use a separate canvas + renderer with `resize(1920, 1080, 1)` (it need not be visible).
- `captureStream(30)` with a requestAnimationFrame loop that calls `render()` every frame also
  works, but stalls when the page is hidden; the requestFrame loop above does not depend on rAF.
- Use `createStitchRenderer(canvas, { preserveDrawingBuffer: true })` only if frames must be read
  outside the rendering task (e.g. `toBlob` later); it costs some speed.
Verified in Chromium: 6 s / 30 fps export of the demo (1024×663, VP9, ~1.1 MB); decoded frames
show the design growing over time.

## 9. Display filters, thread look and outlines (waves K1 / K2: CV-09, CV-10)

Everything is optional and off by default except `showStitches` (true); existing callers see no
change. Layers are built **on demand** (only while their option is on) from the decoded pattern,
uploaded once per `setPattern` / option switch, and drawn with no per-frame upload or allocation.

```ts
renderer.setOptions({
  showStitches: false,      // hide the stitches (jumps, markers, points, outlines, overlay stay)
  needlePoints: true,       // a dot at every needle penetration
  functionMarkers: true,    // badges at trims, stops and colour changes
  flatShading: 0.55,        // flat mode: round-thread shading (0 = solid)
});
renderer.setOutlines([{ points: [x0, y0, x1, y1, …], closed: true, color: '#1f5fbf' }]); // or null
```

### 9.1 Needle points
One point per finite `stitch` command (its position is a penetration), in command order, so
`progress` maps to a count by binary search (`markerCountAtProgress`: commands `< floor(progress)`).
Drawn with the line program as zero-length segments (the capsule distance function makes discs):
a light halo (0.9 CSS px wider, 75 %) then a dark dot (radius 0.12 mm × zoom clamped to 1.3–2.4 CSS
px), colours from the background contrast (`markerColorsFor`). They fade in with zoom
(`smoothstep(1.5, 4, px/mm)`), because below ~50 % the dots would only grey the design.

### 9.2 Function markers
Trims, stops and colour changes at the **needle position** when they happen (their own coordinates
are ignored by contract; before any needle position the command's finite coordinates are used).
Markers at the same position (trim + colour change) get a `slot` and sit side by side. A colour
change carries the **next** block (`block + 1`), so its badge shows the thread to load. Own instanced
program (`MARKER_VS/FS`): one screen-sized quad per marker (radius 0.9 mm × zoom clamped to 5.5–8
CSS px) with a soft shadow, dark outline, white halo and body — trim red with a white ×, stop amber
with pause bars, colour change in the next thread colour. `progress` hides markers that have not
happened yet. Canvas2D draws the same shapes with arcs and strokes.

### 9.3 Flat thread look (CV-09, UX F16)
Flat threads were already as wide as real thread at the current zoom (`threadWidthMm` × zoom, ≥ 1
device px). `flatShading` adds the line program's round-thread shading — darker rims, a soft crown,
a faint highlight — weighted by `smoothstep(2.5, 6, thread px)`, so zoomed-out views stay crisp solid
colour while zoomed-in satin and lettering read as individual threads instead of a flat ribbon with
saw-teeth. The app uses 0.55 (Show ▸ Thread look). WebGL2 only (Canvas2D stays solid).

### 9.4 Outlines (`setOutlines`)
Vector outlines on top of the stitches (below points / markers / overlay): every polyline becomes
segments in the segment instance layout, twice — line colour and a contrasting halo (dark under
light colours, light under dark; luminance > 0.62) — drawn as two instanced calls at 1.4 CSS px with a
3.4 CSS px halo. The app gives this its own renderer instance on a canvas above the stitch canvas, so
an object wireframe costs ~0.2 ms per frame instead of an SVG re-rasterised on every view change.

### 9.5 Cost
300,840 stitches, 1920 × 1080, RTX 3080 (ANGLE / D3D11, headless Chrome), synchronous render +
1-px readPixels, median (p95):

| | Flat | Realistic |
|---|---|---|
| fit, filters off | 0.7 (1.0) ms | 1.2 (1.7) ms |
| fit, all filters + 500 outlines (20k segments) | 0.9 (1.2) ms | 1.2 (1.5) ms |
| 10 px/mm, all filters + outlines | 2.3 (2.7) ms | 1.7 (1.9) ms |

Building the needle-point layer for 300k stitches: one pass + one upload when switched on (about the
cost of `setPattern`). GPU memory: 24 bytes per needle point, 20 per marker, 48 per outline segment.

## 10. Appliqué fabric under the stitches (AP-07)
`renderer.setFabrics(pieces | null)` draws appliqué fabric pieces after the background and before
every stitch (both back-ends; nothing changes without pieces). A `FabricPiece` is
`{ rings: [[x0, y0, x1, y1, …], …] /* design mm, even-odd */, color?: '#rrggbb', image?: CanvasImageSource, tileMm?: 40, fromCommand?: number }`.
The look matches the engine's pictures (`kasnak-render` fabric module): a soft shadow
(0.12 / 0.18 mm offset, 0.3 mm blur), a darker rim inside the cut edge, a plain-weave texture on
plain colours (0.5 mm yarns, only once a yarn is ≥ 2 device px) and photos tiled every 40 mm from
their centre square; no colour and no image = light linen `#d9c7a7`. `fromCommand` hides a piece
while `progress` is below it, so the simulation and the sew-out video lay the fabric down at the
appliqué's placement stop.

- **WebGL2:** the visible pieces are rasterised with Canvas2D (`OffscreenCanvas`, else a DOM canvas)
  into one texture over their world bounds at the power-of-two px/mm nearest the zoom (≤ 4096 px per
  side) and drawn as one world-space quad (`FABRIC_VS/FS`). Panning costs nothing; a new raster is
  made only when the pieces, their visibility or the zoom level change.
- **Canvas2D:** the pieces are drawn directly every frame.
- Helpers for other 2D surfaces: `drawFabricPieces(ctx, pieces, view, cssW, cssH, dpr)`,
  `drawFabricPiecesWith(ctx, pieces, pxPerMm, tx, ty)`, `visibleFabrics`, `planFabricRaster`.

## 11. Final product: spread thread (PLAN.md D-96)
`setOptions({ spread: true })` draws the stitches as a sewn piece shows them (Final look). The
pattern is the engine's `topPattern` (no underlay, travel or lock stitches); the renderer adds how
thread lies once sewn (`src/spread.ts`, unit-tested):

- **Spacing** of each stitch (once per pattern, ~110 ms for 30,000 stitches in Node): the nearest
  stitches of the same run lying within 20° of parallel beside its midpoint, one on each side, the
  nearer of the two; skipped: its own neighbours in the stream (a satin's return stitch, the next
  stitch of a fill row) and stitches on the same line (bean stitch). Fanning stitches count the far
  end. A satin (the stitch turns back over itself) has half the distance to its next stitch in the
  same direction. Neighbours on one side only (outlines, edge rows) or threads over 0.65 mm apart
  (light fills, ripple, stipple) = no spread. Stored in the alpha byte of the stitch instances
  (`spacing / 0.65 × 255`; colours are opaque, so the byte was unused).
- **Thread:** never thinner than the thread, 1.08 × the spacing where rows lie open, so they close
  up and nothing sewn before shows between them. Spread threads are lit evenly across (diffuse light
  from straight above, flat highlight centred): packed rows (fills sew adjacent rows half the
  spacing apart, D-33) overlap, and the half left showing then looks the same whichever way a fill
  section was sewn, so sections no longer show as light and dark bands.
- **Band:** a matte band of the thread colour (× 0.78), 1.15 × two spacings wide with square ends,
  drawn under the threads (`LINE` program, `u_base`): it fills the triangles at a satin's edges, the
  gaps at round thread ends and uneven rows.
- **Order:** all bands first, then all threads, both at their run's depth (`LEQUAL`): a run's band
  lies under its own threads and hides the threads of earlier runs; realistic drop shadows still
  fall only on earlier runs. Flat mode uses the same depth pass.
- Running stitches and details without spread keep the thread width and get no band. Canvas2D
  ignores `spread` (threads only).
