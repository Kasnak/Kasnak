# AI subsystem (`kasnak-ai`, `kasnak-tools`)

Owner: **ai team**. Plan: `PLAN.md` §11, D-32 (MCP), journey 5 in §9.2 ("make the leaves satin
and the text bolder" → preview → apply as one undo step).

- `kasnak-ai` (desktop only, never compiled to WebAssembly) talks to AI providers, keeps API keys
  in the OS keychain and runs the **assistant**: a chat whose tool calls edit a *scratch copy* of
  the design. The result is a **proposal** — one `Command::Batch` — that the app previews and
  applies. The assistant never touches the user's document itself.
- `kasnak-tools` (also wasm32) is the **one tool set** shared by the assistant, the MCP server and
  WebMCP (§5): definitions with JSON schemas and MCP hints, execution on an `Engine` (one undo step
  per mutating call), the agent guide and the compact design context.

## 1. How the desktop app calls it

```text
user sends a chat message
  └─ app: snapshot = engine.design().clone(); rev = engine.revision()      (no lock held while awaiting)
  └─ app: key = load_api_key(&provider.id)?
  └─ turn = assistant_turn(&provider, key.as_deref(), &messages, &snapshot, &selection).await?
        reply      → show in chat
        changes    → show as a bullet list under the reply
        usage      → show tokens (PLAN §11.4)
        proposal   → Some(Command::Batch{label:"AI: …"}) or None
  └─ preview: engine.preview_pattern(proposal.clone()) → render dimmed/diff on canvas
  └─ "Apply":   engine.apply(proposal)      → ONE undo step, undo label "AI: …"
     "Discard": drop it
```

- Mapping to `packages/engine-api` `AiApi`: `presets()` → `default_providers()`; `chat()` →
  `assistant_turn` (the serde JSON of `AssistantTurn` is exactly `AiTurn`); `listModels()` →
  `list_models`; `testProvider()` → `test_connection` (`Ok(msg)` → `{ok: true, message}`,
  `Err(e)` → `{ok: false, message: e.to_string()}`); `saveProvider(config, apiKey)` →
  `store_api_key` / `delete_api_key` (`''`) and store the config JSON (never the key);
  `has_key` = `load_api_key(id)?.is_some()`.
- **Stale proposals:** the proposal is computed against the snapshot. `UpdateObject` carries the
  whole object, so applying it after the user edited the same object overwrites that edit, and
  it fails if an edited object was deleted. Compare `engine.revision()` with the revision at
  request time and disable "Apply" (or ask to re-run) when it changed.
- All futures are `Send` and need a Tokio runtime (Tauri's async commands provide one). Calls
  take seconds (cloud) to minutes (local CPU models); run them in an async command and show a
  spinner. Errors are human-readable: provider problems are `Error::Other(message)` — show
  `e.to_string()` as is.
- Never call any function without a user action (PLAN §11.4).

## 2. Public API

Frozen (see `docs/contracts.md`): `ProviderKind`, `ProviderConfig`, `Role`, `ChatMessage`,
`Usage`, `AssistantTurn`, `default_providers`, `assistant_turn`, `list_models`,
`test_connection`, `store_api_key`, `load_api_key`, `delete_api_key`.

Additions:

| Item | Purpose |
|---|---|
| `supports_vision(&ProviderConfig) -> bool` | Whether the chat model can see images (decides if `render_preview` is offered). |
| `suggest_regions(config, key, image, &design, &regions) -> Result<RegionSuggestions>` | P1 vision suggestions (§7). |
| `suggestions_to_command(&design, &[RegionSuggestion]) -> (Option<Command>, Vec<String>)` | Turn suggestions into a proposal + change lines. |
| `RegionSuggestion`, `RegionSuggestions` | Suggestion data (serde, snake_case). |
| `MAX_TOOL_ROUNDS` (8), `KEYCHAIN_SERVICE` ("kasnak"), `MAX_SUGGEST_IMAGE_BYTES`, `MAX_SUGGEST_REGIONS` | Limits/constants. |

## 3. Providers

| Kind | Endpoint | Auth | Tools | Images |
|---|---|---|---|---|
| `open_ai_compatible` (OpenAI, Ollama, LM Studio, llama.cpp, vLLM, OpenRouter) | `POST {base}/chat/completions` | `Authorization: Bearer <key>` **only if a key is given** | `tools[{type:function,function:{name,description,parameters}}]` → `message.tool_calls` (JSON-string arguments) → `role:"tool"` messages | `image_url` parts with data URLs; a tool image is sent as an extra user message (tool messages cannot hold images) |
| `anthropic` | `POST {base}/v1/messages` | `x-api-key`, `anthropic-version: 2023-06-01` | `tools[{name,description,input_schema}]` → `tool_use` blocks → `tool_result` blocks (`is_error` on failures) | `image` blocks (base64), also inside `tool_result` |
| `gemini` | `POST {base}/v1beta/models/{model}:generateContent` | `x-goog-api-key` | `tools[{functionDeclarations}]` → `functionCall` parts → `functionResponse` parts | `inlineData` parts |

- **Model lists:** OpenAI `GET {base}/models`; Anthropic `GET {base}/v1/models?limit=1000`
  (follows `has_more`/`last_id`); Gemini `GET {base}/v1beta/models?pageSize=1000` (follows
  `nextPageToken`, keeps models supporting `generateContent`, strips `models/`). Sorted, deduped.
- **Base URLs** are normalised: trailing `/` removed; OpenAI-compatible URLs that are only a host
  get `/v1` (`http://localhost:11434` → `…/v1`); Anthropic strips a trailing `/v1`, Gemini a
  trailing `/v1beta`/`/v1`. Only `http(s)://` is accepted.
- **Request details:** OpenAI-compatible requests send no `max_tokens`/`temperature` (newer
  OpenAI models reject them; servers have good defaults) and `stream: false`. Anthropic sends
  `max_tokens: 4096`. Gemini tool schemas are reduced to the OpenAPI subset Gemini accepts
  (`type, description, properties, required, items, enum, minimum, maximum, nullable,
  minItems, maxItems`); tools without parameters omit `parameters`. Anthropic content blocks and
  Gemini parts (incl. `thoughtSignature`) are echoed back verbatim on the next round.
  `<think>…</think>` blocks of local reasoning models are removed from answers.
- **Usage:** summed over all rounds. OpenAI `prompt_tokens/completion_tokens`; Anthropic
  `input_tokens` (+ cache creation/read) / `output_tokens`; Gemini `promptTokenCount` /
  `candidatesTokenCount + thoughtsTokenCount`.
- **Timeouts:** connect 10 s; chat 120 s (cloud) / 300 s (`local`); model list and connection
  test 30 s. One HTTP client per call (connections are reused across the rounds of one turn).
  TLS: rustls (ring) with webpki + OS root certificates; system proxy settings are honoured.
- **Keys required:** Anthropic, Gemini, `api.openai.com` and `openrouter.ai` fail early with
  "… needs an API key" when no key is stored; other OpenAI-compatible servers are called without.
- **Vision (`supports_vision`):** Anthropic and Gemini: always. OpenAI-compatible: the model
  name contains a known vision family (`gpt-4o`, `gpt-4.1`, `gpt-5`, `o3`/`o4`, `llava`,
  `vision`, `-vl`, `qwen2.5vl`, `gemma3`, `pixtral`, `minicpm-v`, `llama4`, `mistral-small3`, …)
  or `vision_model` equals the chat model.
- **`test_connection`:** lists models (free, no tokens). OK → "Connected to X. Model 'm' is
  available (n models in total)."; the configured model missing → **error** listing a few
  available ones (chat would fail anyway; Ollama `:latest` and Gemini `models/` are matched);
  no model-list endpoint (404/405/501) → a 16-token chat "ping" instead.

### Error messages (all `Error::Other`, English)

| Situation | Message (abridged) |
|---|---|
| connection refused, local provider | "Could not connect to Ollama (this computer) at http://localhost:11434/v1. **Is Ollama running?**" (LM Studio: "…with its local server started?") |
| connection failure, cloud | "Could not reach X (url). Check your internet connection and the base URL." |
| timeout | "X did not answer within 120 seconds." (+ "Local models can be slow…") |
| 401/403 with key | "**API key rejected** by X (HTTP 401). Check the key in the AI settings." |
| 401/403 without key | "X needs an API key. Add your key in the AI settings." |
| 404/400 mentioning the model | "Model 'm' was not found on X. Pick another model…" (Ollama: "…Download it first with: ollama pull m") |
| other 404 | "X answered "not found" (HTTP 404). Check the base URL and the model name." |
| 429 | "Rate limit or quota reached at X. Wait a moment and try again. (provider text)" |
| 5xx / 529 | "X has a problem right now (HTTP 503). Try again later." |
| other 4xx | "X rejected the request (HTTP 400): provider text" |

Provider text is truncated to 400 characters and any occurrence of the API key is replaced by `***`.

## 4. The assistant loop

1. Checks: cloud provider without `consented` → error (nothing sent); missing key; empty model;
   the last message must be a non-empty user message. Empty messages are dropped, consecutive
   same-role messages merged, leading assistant messages dropped (APIs require user-first).
2. A `ToolSession` wraps `kasnak_engine::Engine::with_design(design.clone())` and runs the shared
   `kasnak_tools::call` on it (the tools marked ✱ in §5 are not offered).
3. Up to `MAX_TOOL_ROUNDS` (8) requests: system prompt + history + tools. Tool calls are
   executed in order (max 24 per round; extra calls get an error result) and their results sent
   back. A plain-text answer ends the loop. If the limit is hit, the reply says so and the changes
   made so far are still proposed.
4. Result: `proposal = Command::Batch { commands, label }` with the commands applied to the
   scratch engine, in order (each tool call returns its one command; batches are flattened and
   consecutive `UpdateObject`s of the same object collapsed);
   label `"AI: <single change>"` or `"AI: N changes"`. `None` (and no changes) if nothing changed
   or the final design equals the original. `changes` = one English line per change, e.g.
   `'Leaf 1': fill → satin`, `'Leaf 1': fill spacing 0.4 → 0.3`, `Added thread Navy (#123456) to the palette`.
   Replaying the batch on the original design reproduces the scratch design exactly (tested).
5. Tool failures never abort the turn and never panic: arguments are validated, errors go back
   to the model as `{"error": "…"}` (Anthropic `is_error: true`), and a panic inside engine code
   is caught by `kasnak_tools::call` and reported as an error.

### JSON-in-text fallback (models without native tool calling)

Used when a request with `tools` fails with a message like "does not support tools" / "requires
--jinja" (Ollama, llama.cpp; the provider+model is remembered for the rest of the process), and
whenever a model answers with tool calls written as text instead of native calls.

- The system prompt then contains the tool list (name, description, JSON schema) and asks for
  ```` ```json {"tool_calls": [{"name": "...", "arguments": {...}}]} ``` ```` and plain text when done.
- Results are sent as a user message: `Tool results:` + ```` ```json [{"name", "result"|"error"}] ``` ````.
- The parser accepts fenced blocks (any tag), `<tool_call>…</tool_call>` tags, bare JSON in the
  text, `{"tool_calls":[…]}`, `{"tool_call":{…}}`, `{"name","arguments"|"args"|"parameters"|"input"}`,
  `{"function":{…}}`, `{"tool": name, …flat args}`, arrays, arguments as JSON strings, trailing
  commas. Only names of offered tools count, so JSON the user asked to *see* is not executed. The
  JSON is removed from the visible reply.

## 5. Shared tools (`kasnak-tools`)

One tool set for every agent (PLAN.md D-32): the in-app assistant, the MCP server (`kasnak-mcp`,
desktop live document or headless) and WebMCP in the browser (`kasnak-wasm`). The crate depends
only on `kasnak-core` + `kasnak-engine` (+ `serde_json`, `base64`) and compiles for
`wasm32-unknown-unknown`.

```rust
pub fn definitions(options: &ToolOptions) -> Vec<ToolDef>;   // name, title, description, input_schema, read_only, destructive
pub fn call(engine: &mut Engine, selection: &[ObjectId], name: &str, args: &Value, options: &ToolOptions) -> Result<ToolOutput>;
pub fn instructions() -> String;                              // agent guide (MCP instructions, assistant prompt)
pub fn design_context(design: &Design, selection: &[ObjectId]) -> String;
// ToolOptions { vision, files }  ·  ToolOutput { text, image_png, command, changes }
// pub mod summary: short ids, resolve_object, object_bounds, object_record, key_params … (used by kasnak-ai)
```

**Semantics.**
- Every mutating call applies exactly **one** command with `Engine::apply` (one undo step), labelled
  with the change line (e.g. `'Leaf 1': fill → satin`) or `"<Tool> (n changes)"`, and returns it in
  `ToolOutput::command`. A call that changes nothing applies nothing (`command: None`).
- `undo` / `redo` move through the engine history and return `command: None`.
- Operations the engine does internally (open a `.kas`, import SVG/machine files, new design) run
  on a scratch engine and the difference is applied as **one exact command** (`diff.rs`). So
  `new_design` and opening a `.kas` are undoable here, unlike `Engine::new_design`/`load_kas`
  (unknown data a newer Kasnak stored in a `.kas` is not kept by `open_file`).
- Invalid arguments → `Err(Error::Invalid(message for the model))`, nothing applied. Panics in
  engine code are caught and reported the same way.
- `ToolOutput::text` is compact JSON; `render_preview` sets `image_png`.
- Ids: tools accept the short id (shortest unique UUID prefix, ≥ 8 hex digits, as shown by
  `list_objects`), the full UUID, an exact object name, or a sewing position number. `ids` may be
  omitted (or `"selection"`) to use the selection. **Locked objects are never edited.**

**Tools** (R = read-only, D = destructive hint; ✱ = not offered by the in-app assistant):

| Tool | | Arguments | Effect |
|---|---|---|---|
| `list_objects` | R | `offset`, `limit` | Objects in sewing order (id, name, stitch + key params, thread, shape kind, bounds/size mm). |
| `get_object` | R | `id` | All stitch params, underlay, thread, shape summary, text spec, transform, bounds. |
| `get_design` ✱ | R | `id`? | Full design JSON (≤ 1 MB, else asks for `id`), or one object's JSON. |
| `set_stitch_type` | | `ids`, `type` (run, bean, satin, fill, contour, applique), `params` | New type with defaults (+ params). Closed shapes: all; open lines: run/bean/satin; columns: satin; text: run/satin/fill (sets `glyph_stitch` too); manual/imported: not changeable. |
| `set_params` | | `ids`, `params` (partial; flat keys accepted) | Changes keys of the current type (+ text keys, `underlay` auto/none). Unknown keys → error listing allowed keys. Synonyms: density/row_spacing→spacing, angle/satin_angle/stitch_angle→angle_deg, length↔stitch_length, height→height_mm, center_line→centre_line… Numbers as strings are accepted. On text objects `angle_deg` is the glyph angle (`TextSpec::angle_deg`). |
| `set_thread` | | `ids`, `palette_index` or `color` (`#rrggbb` or a palette thread name), `name` | Reuses a palette entry with the same color, else appends one. |
| `reorder` | | `order` (all ids) or `id` + `position` (1 = first) | `Reorder`. |
| `add_text` | | `text`, `height_mm`, `x`, `y`, `font`, `weight`, `letter_spacing`, `glyph_stitch`, `angle_deg`, `align`, `baseline` (straight/arc/circle), `radius`, thread, `name` | Text object at translate(x, y). Unknown font → error listing built-in fonts. |
| `add_shape` | | `shape` (rect, ellipse, polygon, star, line), `width`, `height`, `x`, `y`, `rotation_deg`, `sides`, `star_points`, `inner_ratio`, `points`, `stitch`, `params`, thread, `name` | Path object (rotation baked in). Default stitch fill (closed) / run (line). |
| `transform` | | `ids`, `dx`, `dy`, `scale`/`scale_x`/`scale_y` (0.05–20), `rotate_deg`, `mirror`, `pivot` (each/group) | Composes onto `Object::transform`; pinned entry/exit points move along. |
| `delete_objects` | D | `ids` | `RemoveObjects`. |
| `auto_sequence` | | – | `Engine::auto_sequence`; returns the `Reorder` it applied. |
| `set_design_settings` | | `name`, `machine`, `hoop` (null = none), `fabric`, `thread_chart`, `travel_threshold` (0–10), `trim_threshold` (0.5–50, null = machine default) | `SetMeta`/`SetSettings`; ids validated against the catalog; a hoop missing on the new machine is cleared. |
| `list_catalog` | R | `kind` (machines, fabrics, fonts, thread_charts, formats), `chart` | Machines with hoops and formats, fabrics, fonts (built-in + system), thread charts (or one chart's threads), export formats, plus the current choice. |
| `import_svg` | | `svg` (text), `width_mm`, `center` | SVG shapes as objects (`Engine::import_svg` on a scratch copy → one command). |
| `apply_command` ✱ | D | `command` (Command JSON object or string) | Raw command for power users; the result is validated (thread indices, unique ids, finite geometry) before the command is applied as given. |
| `new_design` | D | `name`, `keep_settings` (default true) | Empty design, undoable. |
| `undo`, `redo` ✱ | D | – | Engine history; `command: None`. |
| `run_validation` | R | – | `Engine::validate` warnings (max 50). |
| `get_stats` | R | – | Stitches, jumps, trims, color changes, size, estimated minutes. |
| `export_design` ✱ | R (D with files) | `format` (dst, pes, jef, exp, vp3, kas); with `files`: `path`, `overwrite` | Base64 bytes + size + suggested file name, or writes `path` (refuses to replace a file unless `overwrite`). |
| `render_preview` | R | `size_px` (256–1024) | PNG via `Engine::render_png`. Only with `options.vision`. |
| `open_file` ✱ | D | `path` | Native + `options.files` only. `.kas` replaces the document (undoable); `.svg`/machine files are imported. Max 64 MB. |
| `save_design` ✱ | D | `path` (.kas), `overwrite` | Native + `options.files` only. |

The in-app assistant offers everything except the ✱ tools (history, raw JSON and file/export tools:
its changes are a proposal the user applies or discards). `select` from PLAN §11.3 is not a tool.

### Safe parameter ranges (clamped; clamping is reported to the model in `notes`)

Density (`spacing`) follows PLAN D-33: measured between needle points on the same satin rail /
fill rows sewn in the same direction, so neighbouring stitches/rows are half the spacing apart.

| Type | Ranges |
|---|---|
| run | length 1.0–6.0, repeats odd 1–9 (3 = bean) |
| satin | spacing 0.25–0.8, pull_comp 0–1.0, pull_comp_percent 0–0.5, split_width 5–12, width 0.8–12, short_stitches bool, centre_line bool, **angle_deg**: `null`/`"auto"` = automatic (stitches turn with the shape, default) or a number = fixed angle normalised to [0, 180) (0 = horizontal, clockwise positive) |
| fill | angle_deg any (→ 0–360), spacing 0.25–1.0, stitch_length 2.0–7.0 (default 4.0), stagger 2–5, pull_comp 0–1.0, min_segment 0.2–2.0, travel_inset 0–2.0 |
| contour | spacing 0.25–1.0, stitch_length 1.0–6.0, spiral, inward |
| applique | tack_down_width 0.5–4.0, cover_width 1.0–10.0, cover_spacing 0.25–0.8, stops |
| text | text 1–500 chars, height_mm 2–300, letter_spacing −5–20, line_spacing 0.5–3, weight 0.5–3.0, align, glyph_stitch, angle_deg (optional, [0, 180), null = automatic) |
| shapes / moves | sizes 0.5–1000 mm, positions ±2000 mm |

Angle changes appear in the change lines with degrees, e.g. `'Border': satin angle_deg automatic → 30°`,
`'Border': satin angle_deg 0° → automatic`. The design context shows satin `"angle_deg": "auto"` or the
fixed angle, `centre_line`/`width` for border loops, and `glyph_angle_deg` for text. The `angle_deg`
schema is `{"type": "number", "nullable": true}` so Gemini can emit `null`.

**Schemas** use only `type, description, properties, required, items, enum, minimum, maximum,
nullable`; every object schema has `properties` (the MCP, OpenAI, Anthropic and Gemini subset;
checked by a test).

## 6. Prompts

The assistant's system prompt (`kasnak-ai/src/prompt.rs`) = its own rules + `kasnak_tools::instructions()`
(the agent guide that MCP clients also get as server instructions) + the text protocol (if needed) +
`kasnak_tools::design_context()`. The rules: changes are a previewed proposal (one undo step; undo,
export and file tools are not available in chat); *make minimal changes, never invent ids, ask when
unclear, explain in 1–3 sentences*; **reply in the language of the user's last message** (Turkish →
Turkish). The guide covers what Kasnak is; units
(mm, origin = hoop centre, Y down, clockwise angles); sewing order = object order; stitch types
with parameter ranges and defaults (PLAN §6), including **fixed vs automatic satin angle**
("make the satin stitches horizontal" → `angle_deg 0`, "vertical" → 90, "back to turning satin" →
`null`) and satin border loops (`centre_line`); the D-33 density convention; text weight and glyph
angle; threads; density vs. fabric; and a workflow (look first with list_objects/get_design and
list_catalog, make small changes, check get_stats/run_validation/render_preview, undo mistakes,
export at the end in the machine's format).

The **design context** follows: name, machine, fabric, hoop, overall size, the palette (index,
name, hex; max 64), every object as one compact JSON line (max 150; more via `list_objects`):
`{"n":1,"id":"1a2b3c4d","name":"Leaf 1","stitch":"fill","params":{"angle_deg":45,…},"thread":4,"color":"#00843d","thread_name":"Green","shape":"closed shape","bounds":[x0,y0,x1,y1],"size":[w,h]}`
(text objects add text/height/weight; hidden/locked flags), and the selection. Bounds come from
geometry (no stitch generation); text bounds are estimated (0.6 × height per character).

## 7. Vision suggestions (P1)

`suggest_regions(config, key, image, &design, &regions)` sends the source image (PNG/JPEG/WebP/GIF,
≤ 4.5 MB — downscale to ~1024 px) and one JSON line per region (id, current type, key params,
color, bounds, size, area mm², average width ≈ 2·area/perimeter) to `vision_model` (or `model`),
asking for `{"regions":[{"id","stitch","angle_deg","order","reason"}]}` (Gemini: JSON response
mode). Answers are parsed leniently, ids validated against the requested regions, stitch names
normalised (`keep` → `None`), angles to 0–360. `regions` empty = all objects (max 100). Errors:
non-vision model ("cannot look at images"), consent, key, provider errors as in §3.
`suggestions_to_command` applies them through the same tools (so shape compatibility is
enforced; misfits are skipped) and permutes the ordered regions within the slots they already
occupy. Suggested app flow: after auto-digitize, "Ask AI for stitch suggestions" → preview → apply.

## 8. Keychain

`keyring` v3: Windows Credential Manager, macOS Keychain, Linux Secret Service (pure-Rust
crypto). Service `"kasnak"`, account = provider id (1–200 chars). `load` of a missing key →
`Ok(None)`; `delete` of a missing key → `Ok(())`; storing an empty key → `Error::Invalid`.
Keychain errors are `Error::Io("Could not access the OS keychain: …")` and never contain the key.

## 9. Privacy and safety (PLAN §11.4)

- No network traffic unless the app calls a function after a user action; nothing in the
  background, no telemetry.
- Design data and images go to a cloud provider only when `ProviderConfig::consented` is true
  (enforced here too); local providers need no consent. Model listing / connection tests send no
  design data and need no consent.
- Keys only live in the OS keychain; they are sent only in auth headers marked *sensitive*
  (hidden from `Debug`), never logged, and scrubbed from error messages.
- The assistant cannot change the document directly; every change is a previewed, undoable proposal.

## 10. Tests

`cargo test -p kasnak-tools` (`tests/tools.rs` on a real `Engine`):
- every tool's schema uses only the shared JSON-schema subset, names are unique snake_case,
  read-only/destructive hints are set; file tools exist only with `files` (and cannot be called
  without it); `render_preview` only with `vision`;
- **each mutating tool is exactly one undo step**: revision +1, the returned command replayed on
  the original reproduces the result, one `undo` restores the original and nothing more is left
  to undo; `auto_sequence` is at most one step; `undo`/`redo` tools;
- **read-only tools change nothing** (revision, design and history unchanged);
- invalid arguments for every tool → `Error::Invalid`, document untouched; clamping/aliases,
  threads, shapes/text/transform/reorder/delete replay, locked objects, satin/text angles,
  settings + catalog, raw-command validation, `get_design` round trip, export as base64, file
  tools round trip (save → overwrite refusal → open as one undo step → SVG import → export to path);
- `cargo check -p kasnak-tools --target wasm32-unknown-unknown`.

`cargo test -p kasnak-ai` (no network, no real keys):
- unit tests per module: request bodies and response parsing for each protocol, schema
  sanitising, base-URL normalisation, error mapping, fallback parser, the tool session
  (flattened commands replay exactly, tools not for the assistant are refused);
- `tests/mock_providers.rs`: a `std::net::TcpListener` mock server records requests (method,
  path, headers, JSON body) and replays scripted answers: full tool loops for OpenAI, Anthropic and
  Gemini ("make the selected object satin" → proposal → `Engine::apply` → one undo step),
  invalid tool arguments returned to the model, text-protocol fallback after a "does not support
  tools" error, max-rounds stop, HTTP error mapping and key scrubbing, connection refused →
  "Is Ollama running?", consent/key checks, model listing with pagination, connection tests,
  vision suggestions, `Send` futures;
- `keychain_roundtrip` is `#[ignore]` (touches the real OS keychain):
  `cargo test -p kasnak-ai -- --ignored`.

## 11. Known gaps

- Change lines and the "stopped after max steps" note are English (the model's reply follows the
  user's language). The UI may translate known patterns later.
- No streaming of partial answers; no cancellation API (drop the future to cancel).
- Text bounds are estimates; transforms of text objects pivot on the estimate.
- Vision detection for OpenAI-compatible servers is a name heuristic; set `vision_model` to the
  chat model to force it.
- `render_preview`, `get_stats`, `run_validation` and `auto_sequence` depend on the stitch engine;
  if generation fails the model gets an error result.
- No cost estimate (only tokens); prices differ per provider/model.
