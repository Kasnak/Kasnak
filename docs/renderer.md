# @kasnak/renderer

WebGL2 stitch renderer used by the desktop app and Kasnak Web: draws the planned stitch stream in
**flat** (coloured lines) or **realistic** (thread-like) mode, with a selection overlay, jump
display and the sew-out simulator (`progress`). Falls back to Canvas2D (flat only) when WebGL2 is
not available. No runtime dependencies; raw WebGL2.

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
- **Simulator.** `setOptions({ progress: n })` draws only segments completed by the first `n`
  commands; `progress: undefined` draws everything. No re-upload, O(log n) per frame — animate it
  freely. `needlePosition(buffer, n)` gives the needle marker position for the UI overlay.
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
| `src/segments.ts` | pure: command stream → stitch / jump segments, runs, progress → instance count, GPU packing |
| `src/color.ts` | pure: hex parsing, per-block palette with fallbacks |
| `src/style.ts` | pure: per-frame style (widths, fades, alphas) written into a reused object; option merging |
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

## 4. Rendering

**Instancing.** One instance per segment: `f32 x0,y0,x1,y1 | u8 rgba | f32 run` (24 bytes),
uploaded once per `setPattern` / `setOverlay` (`STATIC_DRAW`). A static 8-vertex corner buffer
holds two quads (shadow, thread) and a 12-index buffer; flat draws use only the thread quad
(6 indices), realistic draws both. The vertex shader stretches the quad along the segment, padded
by half the thread width + 1 px AA margin, so the fragment shader can compute the exact distance to
the segment: capsule shape (round ends) and analytic anti-aliasing, no MSAA.

Per frame, at most 4 draw calls: stitches, jumps, overlay glow, overlay core. No allocations and
no uploads in `render()`; uniforms only.

Widths: thread = `threadWidthMm` (default 0.4 mm) × zoom × dpr, never below 1 device px. Jumps:
1.2 CSS px, dashed 5/3 CSS px, thread colour tinted 35 % towards a grey that contrasts with the
background (dark grey on light/transparent, light grey on dark). Overlay: 1.15 × thread width
+ 0.5 px, plus a 4 CSS px glow at 35 % opacity. `dimmed`: main pattern at 28 % opacity.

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

## 5. Performance

Measured in the demo (Chromium, this dev machine's GPU, 466×733 canvas, 301,320 stitches,
synchronous `render()` + 1-pixel `readPixels`, i.e. CPU + GPU + flush):

| View | Flat | Realistic |
|---|---|---|
| Whole design (0.38 px/mm) | 6.2 ms | 9.0 ms |
| Zoom 10 px/mm | 3.7 ms | 5.7 ms |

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

## 7. Limits and known gaps

- Thread colours are opaque (alpha in thread colours ignored); background and overlay colours may
  carry alpha (`#rrggbbaa`).
- Realistic look is a stylised model: no fabric texture (background is a flat colour by
  contract), no thread compression/pull, metallic threads look like rayon.
- Canvas2D fallback: flat only, strokes per colour run; slower than WebGL2 at 300k stitches.
- Shadows are per run, so two overlapping objects sewn without any trim/jump/colour change between
  them do not shadow each other.
- Partial last stitch during simulation is not interpolated (`progress` is floored).
