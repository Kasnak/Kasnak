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
          assets = document_assets(&engine)                                (shared Arcs, no copy)
  └─ app: key = load_api_key(&provider.id)?
  └─ turn = assistant_turn_with_assets(&provider, key.as_deref(), &messages, &snapshot, &selection, &assets).await?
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
| `document_assets(&Engine) -> DocumentAssets` | The assets the design uses (embedded fonts, backdrop image, appliqué fabric photos) as `(name, Arc<Vec<u8>>)`, shared, not copied; take them with the snapshot. |
| `assistant_turn_with_assets(config, key, messages, &design, selection, &assets)` | `assistant_turn` with the assets copied into the scratch engine (`put_font_asset` / `put_asset`, same content-addressed names), so text in embedded fonts can be converted to objects and measured; `assistant_turn` = the same with no assets. |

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
only on `kasnak-core` + `kasnak-engine` + `kasnak-render` (hooping previews) (+ `serde_json`,
`base64`) and compiles for `wasm32-unknown-unknown`.

```rust
pub fn definitions(options: &ToolOptions) -> Vec<ToolDef>;   // name, title, description, input_schema, read_only, destructive
pub fn call(engine: &mut Engine, selection: &[ObjectId], name: &str, args: &Value, options: &ToolOptions) -> Result<ToolOutput>;
pub fn instructions() -> String;                              // agent guide (MCP instructions, assistant prompt)
pub fn design_context(design: &Design, selection: &[ObjectId]) -> String;
// ToolOptions { vision, files }  ·  ToolOutput { text, image_png, command, changes }
// pub mod summary: short ids, resolve_object, object_bounds, object_record, key_params … (used by kasnak-ai)
//   + K1/K2: current_hoop, current_custom_fabric, hoop_text, run_style_name, group_short_id,
//     group_label, resolve_group, group_chain, group_objects, groups_json
//   + K4/K5: link_kind_text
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
| `list_objects` | R | `offset`, `limit`, `same` (thread, stitch, size), `like` | Objects in sewing order (id, name, stitch + key params, thread, shape kind, bounds/size mm, group, non-default connector / remove_overlaps / angle-line count) and the groups. With `same` = **select same** (SE-03): the visible, unlocked objects with the same thread / stitch type / a similar size (width and height within 15 %, ≥ 0.5 mm) as `like` (default: the selection), with their `ids` — tools cannot change the app's selection, so the model passes these ids on. |
| `get_object` | R | `id` | All stitch params, underlay, lock stitches, connector, remove_overlaps, angle lines (design mm), groups, thread, shape summary, text spec (incl. K4 effects), transform, bounds; K4/K5: guide, envelope preset, pins (design mm), text / fill effects, link role, sewing unit. |
| `get_design` ✱ | R | `id`? | Full design JSON (≤ 1 MB, else asks for `id`), or one object's JSON. |
| `set_stitch_type` | | `ids`, `type`, `params` — or `from` | Types: run, bean, backstitch, stem, blanket, alternating, handmade, satin, open_zigzag, fill, contour, applique, stipple, cross, open_fill, knockdown, lattice (SP-02 lace base: open fill, lattice pattern, 2 mm), motif_run (lines), motif_fill (closed shapes and satin columns). A new kind starts from its defaults (+ the preset the name implies: run style, open zigzag = satin 2 mm fixed spacing, knockdown = `defaults::knockdown_params`); the same kind keeps its parameters and gets only the preset. Closed shapes: all; open lines: run types / satin / open_zigzag; columns: satin; text: run/satin/fill (sets `glyph_stitch` too); manual/imported: not changeable. **`from`** = paste stitch settings (SE-13): stitch type + parameters, underlay, lock stitches, remove_overlaps and connector of that object; objects whose shape cannot take it are skipped and listed (text only takes the same stitch type), as in the app. |
| `set_params` | | `ids` (`["all"]` = every object), `params` (partial; flat keys accepted) | Keys of the current type (incl. all wave K2 parameters, see the ranges below) + text keys + object keys every object has (`name`, `visible`, `locked`, `connector`, `remove_overlaps`, `angle_lines`, lock stitches, `underlay`) + K4/K5 keys (§5c: text effects, `guide`, `envelope`, `pins`, fill options, appliqué `fabric`, motif parameters; references to threads, motifs and patterns are checked after the change). Unknown keys → error listing allowed keys. Synonyms: density/row_spacing→spacing, angle/satin_angle/stitch_angle→angle_deg, length↔stitch_length, height→height_mm, center_line→centre_line, gradient→density_profile, rough→rough_edge, after→connector, a run's width→stem_width / spacing→tooth_spacing, a nested `locks {style, length, count, …}` … Numbers as strings and percentages for fractions ("30%", 30 → 0.3) are accepted. On text objects `angle_deg` is the glyph angle (`TextSpec::angle_deg`). Locked objects are refused unless the call unlocks them (`locked: false`) or only shows / hides / locks them (`visible` / `locked` alone, like the app's show all / hide unselected); unlock all = `ids ["all"]`, `{locked: false}`. |
| `set_thread` | | `ids`, `palette_index` or `color` (`#rrggbb` or a palette thread name), `name` | Reuses a palette entry with the same color, else appends one. |
| `reorder` | | `move` (forward = one step later, backward, start, end) + `ids` + `blocks`; or `order`; or `id` + `position` (1 = first) | SQ-02: each moved object passes one unmoved neighbour (or all go first / last); `blocks: true` moves the colour blocks (runs of the same thread) holding them. `order` with all ids = the new order; with some = SQ-03 "sew in click order" (they start where the earliest of them was). Labels "Sew 2 objects one step later", "Move colour block first". |
| `add_text` | | `text`, `height_mm`, `x`, `y`, `font`, `weight`, `letter_spacing`, `glyph_stitch`, `angle_deg`, `align`, `baseline` (straight/arc/circle), `radius`, `params`, thread, `name` | Text object at translate(x, y). Unknown font → error listing built-in fonts. `params` = any `set_params` keys at creation (envelope, border, placeholder …); a height outside the font's recommended range is noted. |
| `add_shape` | | `shape` (rect, ellipse, ring, polygon, star, line), `width`, `height`, `x`, `y`, `rotation_deg`, `corner_radius` (rect), `band` (ring, default 4), `sides`, `star_points`, `inner_ratio`, `points`, `stitch`, `params`, thread, `name` | Path object (rotation baked in). Default stitch fill (closed) / run (line); `stitch` also lattice, motif_run, motif_fill. Rounded rectangles as the app builds them (IN-02); a ring (IN-03) is a satin column with the outer and inner ellipse as closed rails and 8 radial rungs. |
| `transform` | | `ids`, `dx`, `dy`, `scale`/`scale_x`/`scale_y` (0.05–20), `rotate_deg`, `mirror`, `mirror_line` [x1, y1, x2, y2], `pivot` (each/group), `pivot_point` [x, y], `copies` (1–200), `match` (width/height/size) + `reference`, `center` | Composes onto `Object::transform`; pinned entry/exit points move along. `mirror_line` = AR-06. **`copies`** = duplicate / step and repeat (SE-08): n copies, the k-th transformed k times (circular arrays with `rotate_deg` + `pivot_point`), sewn right after the originals, groups copied with new ids, locked originals allowed; no transform = 3 mm like Ctrl+D. **`match`** = AR-02 make same width / height / size as the reference (default: the last id); a group whose objects are all given counts as one unit; locked objects are skipped. **`center`** centres the result on the hoop centre (with `rotate_deg` 90 + `pivot` group = HO-04 rotate to fit). |
| `delete_objects` | D | `ids` | `RemoveObjects`. |
| `auto_sequence` | | – | `Engine::auto_sequence`; returns the `Reorder` it applied. |
| `reduce_thread_stacks` | | `ids` (default: selection, else the whole design) | `Engine::thread_stack_fix` applied as one step "Reduce thread stacks" (the layer cap: satins on a stack lose their underlay, tight turns become tatami patches, fills under a stack get a lighter underlay and drop hidden stitching, locks move out); returns spots / area / most layers before and after. Fixes the `thread_stack` issue. |
| `set_design_settings` | | `name`, `author`, `notes`, `machine`, `custom_machine` ({brand, model, based_on, formats, needles, trimmer, color_change, trim_mode, trim_jumps, max_stitch, min_stitch, max_jump, trim_threshold, hoops, notes} or null), `fabric_color` (#rrggbb or null), `hoop` (null = none), `custom_hoop` ({name, width, height, shape rect/oval} or null), `fabric`, `custom_fabric` ({name, based_on, spacing_factor, pull_comp_add, underlay, notes} or null), `thread_chart`, `travel_threshold` (0–10), `trim_threshold` (0.5–50, null = machine default), `travel_length` (1–5), `start` / `end` (auto, centre or "x,y"), `update_defaults`, `basting` (off, first, before_first_stop), `basting_margin` (1–30), `hooping` {overlap 0–10, prefer_edges, registration_marks, baste_each}, `lace` | `SetMeta`/`SetSettings`; ids validated against the catalog; `machine` and `thread_chart` also accept the custom machine (id or "brand model") and the user's charts. OU-03: `custom_machine` is copied into `settings.custom_machine` (id `user-<uuid>`, numbers in `sanitize_machine`'s safe ranges, adjusted fields noted) and selected, with the smallest of its hoops the design fits in (the app's `fittingHoop`) unless the current hoop is on it. D-44: `custom_hoop` / `custom_fabric` are copied into `settings.custom_hoop` / `custom_fabric` (id `user-<uuid>`) and selected; `hoop` / `fabric` accept them by id or name; a selected custom hoop survives a machine change (a machine hoop missing on the new machine is cleared). `update_defaults` applies `Design::defaults_upgrade_commands` (D-48, D-53): `defaults_version = DEFAULTS_VERSION` and every value the user never changed (satin spacing / push compensation, lock stitches) moves to the new defaults, edited values stay; one undo step "Update to current defaults". |
| `list_catalog` | R | `kind` (machines, fabrics, fonts, thread_charts, conversion, formats, motifs, styles, envelopes), `brand` / `search` / `class` (machines), `font`, `chart`, `from`, `to`, `colorway` | Machines with brand, model, class, needles, hoops and formats (MA-01: without `brand` / `search` / `class` only the generic profiles, the current machine and the brands with their number of models; with them at most 40 matching models) (+ the design's custom machine, `custom: true`; the custom hoop under `current`), fabrics (+ the custom fabric), fonts (built-in + system; with `font` one font's recommended height range, characters, kind, category and licence — `Engine::font_info`), motifs (built-in motifs and fill patterns + the design's), styles (the design's + starter styles), envelope presets, thread charts — built-in and the user's charts of this session (`user: true`, D-51) — or one chart's threads, a **conversion** table (CO-06: `from` a chart or `"design"` = the used threads, in `colorway`, `to` a chart: nearest thread by CIEDE2000, ΔE00, quality exact / close / fair / poor), export formats (+ svg, dxf, pdf), plus the current choice. |
| `digitize_image` | | `path` (file mode only), `image_base64`, `width_mm` / `height_mm`, `style`, `max_colors`, `detail`, `min_region_mm2`, `remove_background`, `outlines`, `thread_chart`, `crop`, `portrait_detail` | Picture to embroidery (`Engine::auto_digitize`, the app's panel with its defaults). Without `path` and `image_base64` it takes the design's tracing image, so an assistant in the open window needs no file access. One undo step; answers with the threads, the size and the spots over 6 thread layers (D-124). |
| `import_svg` | | `svg` (text), `width_mm`, `center` | SVG shapes as objects (`Engine::import_svg` on a scratch copy → one command). |
| `shape_objects` | D | `op`, `ids`, `overlap`, `distance`, `style`, `width`, `tolerance`, `smooth`, `line`, thread, `fabric_color`, `name`, `point`, `target`, `keep` | The app's Shape menu (§5a) on `kasnak_engine::shaping`, plus `reverse` (SQ-13, §5b) and K4/K5 `text_to_objects`, `split_at`, `batch_applique`, `stamp` (§5c); `stitches_to_objects` (D-118, `Engine::convert_stitches`). |
| `edit_groups` | | `op` (group, ungroup, rename, hide, show, lock, unlock, collapse, expand, branch, redwork, unbranch), `ids`, `group`, `name`, `parent` | Groups (AR-08, D-43) as one `SetGroups` (hide / lock: the group's objects); branch / redwork / unbranch (SQ-09, SQ-10, D-61) as one `SetBranches` (§5c). |
| `edit_guides` | | `op` (add, move, remove, clear, centre), `orientation`, `position`, `to`, `guides` | Guide lines (CV-05) as one `SetGuides`. |
| `list_comments` | R | `status` (open, resolved, all; default all) | Canvas comments (`Design.comments`): `n` (the pin number = list position + 1), short `id`, `text`, `at`, `object` + `object_label`, `resolved`, `author` (user / assistant), `created`; open / resolved counts. |
| `add_comment` | | `text`, `at` [x, y], `object`, `reply_to` (number or id) | The assistant's own pin (`author: assistant`, `created` = now on native), one `SetComments` ("Add comment"). Placed at `at`, else beside the comment it replies to (+4, +4 mm, on the same object), else on the object's centre. |
| `resolve_comment` | | `comment` (number or id), `resolved` (default true; false reopens) | One `SetComments` ("Resolve comment" / "Reopen comment"); nothing applied when already so. |
| `edit_palette` | | `op` (remove_unused, update, add, split, shuffle, convert, needles, suggest_needles), `palette_index`, `color`, `name`, `brand`, `code`, `ids`, `colorway`, `chart`, `needles`, `loaded`, `apply` | CO-09 remove unused threads (objects remapped in the same step, one thread always stays), change / add a palette thread; K3 (§5b): split a thread, shuffle colours, convert to a chart, needle map and suggestion. |
| `edit_colorways` | | `op` (add, duplicate, rename, delete, move, set_threads, set_fabric, make_main), `colorway`, `name`, `chart`, `from`, `to`, `threads`, `fabric_color` | Colorways (CO-08, D-49), one `SetColorways` (+ palette / settings for make_main) per call (§5b). |
| `edit_hoopings` | | `op` (auto, add, update, remove, clear, move_order, repeat, plan), `hooping` (1 = sewn first), `hoop`, `center`, `rotation_deg`, `dx`, `dy`, `name`, `to`, `count`, `direction`, `step` | Multi-hooping (HO-07…HO-11, D-58), one `SetHoopings` per change; every call returns the engine plan (§5c). |
| `edit_roster` | | `op` (set, add_rows, remove_rows, clear), `columns`, `rows`, `indices` | Personalisation list (LT-22, D-56), one `SetRoster`. |
| `edit_links` | | `op` (mirror, wreath, array, update, sync_thread, unlink, remove_copies), `ids`, `link`, `axis`, `centre`, `count`, `kaleidoscope`, `rows`, `cols`, `dx`, `dy`, `on` | Linked copies (AR-18…AR-20, D-59): copies + `SetLinks` in one step (§5c). |
| `edit_styles` | | `op` (save, apply, rename, delete), `ids`, `style`, `name` | Named styles shared with the design + the app's starter styles (CU-07, D-61). |
| `edit_motifs` | | `op` (from_object, rename, delete), `ids`, `motif`, `name`, `kind` (motif, pattern) | Motifs / fill patterns embedded in the design (D-60), one `SetMotifs`. |
| `apply_command` ✱ | D | `command` (Command JSON object or string) | Raw command for power users (incl. `set_groups`, `set_guides`, `set_colorways`, `set_hoopings`, `set_motifs`, `set_roster`, `set_links`, `set_branches`, `set_styles`); the result is validated (thread indices, unique ids, finite geometry) before the command is applied as given. |
| `new_design` | D | `name`, `keep_settings` (default true) | Empty design, undoable. |
| `undo`, `redo` ✱ | D | – | Engine history; `command: None`. |
| `run_validation` | R | `fixes` | `Engine::validate` warnings (max 50) with `position` [x, y] when the engine gives one; a warning without an object lists `near_objects` (topmost first) whose box holds the spot; lace warnings (`lace_island`, `lace_one_direction`, D-60) carry a `fix` hint (lattice). With `fixes: true` (`fixes.rs`) also `fixes`: the calls that clear the problems, ready as `steps` for `batch`, and `left_after_fixes`. Each kind of problem is tried once, for all its objects together, on a private copy, and kept only when it got rarer and the design has no more problems than before (the rule of the app's "Fix all"); nothing that deletes objects is suggested. |
| `get_stats` | R | `colorway`, `quantity`, `cone_m`, `waste` | Stitches, jumps, trims, colour changes, spools, size, estimated minutes and **thread usage** per palette thread (CO-13: top / bobbin m, stitches, needle; totals); with `quantity` / `cone_m` / `waste` a **shopping list** (CV-21: usage × pieces × (1 + waste), same threads grouped, whole cones; bobbin total). |
| `export_design` ✱ | R (D with files) | `format` (dst, pes, jef, exp, vp3, kas, svg, dxf, pdf), `colorway`, `content` (outlines, stitches, applique_pieces), `mirror`, `report` (worksheet, approval, placement), `customer`, `company`, `notes`, `page`, `units`, `language`, `sections`, `roster` (per_name, combined), `hoopings`; with `files`: `path`, `overwrite` | Machine files in any colorway (`export_with`); several machine files: one per roster row or all rows in one file with stops (`export_roster`, LT-22), or one per hooping (`export_hoopings`, HO-07) — with `path` (a folder, created) they are written there, else returned as a base64 list (8 MB in total, larger files listed by name); the `.kas`, SVG / DXF vectors (`export_vector`) and PDF reports (`report`). Writes `path`, else base64 + size + suggested file name (`… <colorway>.pes`); a PDF without file access returns a short summary (bytes, pages, a hint to print from the app) instead of base64. |
| `render_preview` | R | `size_px` (256–1024), `ids` or `region` (zoom), `view` (stitches, layers), `format`, `colorway`, `hooping` | PNG in the colorway's threads on its fabric colour; answers with the part shown (`shown_mm`, `px_per_mm`). `view: layers` paints the thread layers per mm² in the colours of the app's density view and names the thickest spot. `format` exports the machine file in memory, reads it back with our own reader and draws that (`file` = its stitches, colour changes, trims, size and colours); `export_design` answers with the same facts as `read_back` and writes nothing when the file cannot be read back. With `hooping` n: what that hooping sews (`Engine::hooping_pattern`, hoop coordinates, rendered with `kasnak_render`). Only with `options.vision`. |
| `open_file` ✱ | D | `path`, `min_stitch`, `merge_same_color`, `thread_chart`, `lenient` | Native + `options.files` only. `.kas` replaces the document (undoable); SVG, PDF / AI, DXF and machine files are imported. Machine files use the IO-07 import options (`import_file_with`, user charts included) and return `import_report` (removed stitches, merged blocks, mapped threads, warnings). Max 64 MB. |
| `save_design` ✱ | D | `path` (.kas), `overwrite` | Native + `options.files` only. |

The in-app assistant offers everything except the ✱ tools (history, raw JSON and file/export tools:
its changes are a proposal the user applies or discards). `select` from PLAN §11.3 is not a tool.
35 tools with `vision` and `files` (33 without files, 32 without vision either).

### 5a. Waves K1 / K2: same result as the app (D-42…D-48, D-47)

Every K1/K2 design edit the app offers is one tool call and one undo step with a clear English label
(e.g. "Weld 3 shapes", "Group 'Flowers' (3 items)", "Make same size", "Step and repeat: 3 copies of
'A' (each moved by (12, 0) mm)", "Knockdown under 4 objects"). The tools mirror the UI code
(`packages/ui/src/arrange/*`, `tools/knifeTool.ts`, `tools/ringTool.ts`, `lib/userHoops.ts`, …):

| `shape_objects` op | Result (as the app) |
|---|---|
| `weld`, `intersect` | One outline on the **top** object (last in sewing order: keeps id, place, group, stitch settings, its own frame — transform, stitch angle and angle lines stay valid); the others are removed. No overlap → error. |
| `subtract` / `subtract_back` | The top shape is cut out of the lower ones (it stays) / the lower ones are cut out of the top. Shapes cut away entirely are removed. |
| `divide` | Adjoining pieces, front on top, `overlap` mm tuck-under (default 0.3, 0–3); fully covered shapes are removed. |
| `combine` | All closed outlines and holes in the top object (even-odd); pure path data. |
| `break_apart` | Each island (with its holes) / line of a path object becomes an object right after it, named "Name 2", same settings, same group; open pieces of area stitches become runs. |
| `outline` | A run / bean / satin border line / filled ring (`style`, `width` default 2) `distance` mm (−10…20, default 2) around the joined area (`Engine::outline_of`), sewn right after the last of them, in the first palette thread that stands out (ΔE00 ≥ 15) from the object's thread and ≥ 20 from the fabric colour (`fabric_color`, default the app's natural #f4f1ea), or the given thread. |
| `simplify` | Fewer nodes within `tolerance` mm (0.02–3, default 0.2; scaled into the object's frame); reports "120 → 34 nodes". |
| `close_path` | Open lines with ≥ 3 points closed (straight or `smooth`); a satin line keeps its border look (`centre_line`). |
| `remove_holes` / `fill_holes` | Outer outlines only / every hole as a new "Hole fill" object right after the shape (exactly, or `overlap` mm larger), with the shape's area stitch (else fill), in the given thread (default: the shape's), in its group. |
| `knife` | Path objects cut along `line` (≥ 2 points, `overlap` 0–3): each piece is a new object ("Name 1", "Name 2" …, design coordinates, no angle lines / entry / exit) at the original's place. Without ids and selection every visible, unlocked path object near the line is tried. The pieces also join the original's group (the app's knife drops them from the group — a small deliberate improvement). |
| `knockdown` | `offset(outline_of(objects), 2 mm)` as `open_fill` with `defaults::knockdown_params()`, sewn first (before the earliest of them), in the palette thread closest to the fabric colour; default = the whole design (existing grid knockdowns excluded). |

Locked objects and objects an op does not apply to (open lines for booleans, text — convert it
first with `text_to_objects`, manual / imported stitches) are skipped and listed in `skipped`; when too few
remain the call fails with the reasons. Groups (`edit_groups`): `group` nests the new group inside
the group that already holds all the objects (or `parent`); a group whose objects are all given
moves in as a whole; `ungroup` moves members and child groups up one level; nothing changes the
sewing order. Guides: within 1 mm counts as "that guide"; `centre` adds the two hoop-centre guides.
Custom hoops / fabrics: the app keeps the user's "My hoops / My fabrics" library in its own settings
(not visible to the tools); the tools create and select a copy in the design exactly like choosing
one in the design panel.

### 5b. Wave K3: production, threads and output (D-49…D-53)

Mirrors `packages/ui/src/production/*` (docs/ui.md §16–17); every edit is one undo step with the
app's label ("Add colourway 'Navy'", "Colourway threads (2)", "Make colourway 'Navy' the main
colours", "Split thread", "Shuffle colours", "Convert threads to Madeira …", "Needle map",
"Reverse sewing direction").

- **Colorways** (`edit_colorways`, CO-08): `colorway` = index (0 = first, as `ExportOptions`) or
  name. `add` appends "Colourway N" (same threads as the palette); with `chart` it is the app's
  "Make a <chart> colourway" (used threads → nearest chart thread, named after the chart); with
  `from` a copy. `duplicate` inserts "<name> copy" after it. `set_threads` overrides slots
  (`color: null` = back to the main thread; overrides equal to the palette thread are dropped, as
  `normalizeThreads`). `set_fabric` sets a colorway's fabric (null = like the main design) or,
  without `colorway`, `settings.fabric_color`. `make_main` swaps the palette and the colorway
  (fabric colours too); the other colorways keep their look.
- **Palette followers (D-49):** every tool's commands go through a port of the app's
  `withPaletteFollowers` (`followers.rs`): a palette slot structure change (remove unused, a raw
  palette edit …) re-maps the colorways and the needle map in the same batch (slots matched by
  thread in order, ties broken by the objects the command moves; a same-length recolour keeps
  its indices; only changed values are added). Whole-design differences (open a `.kas`, new
  design, imports) are applied as they are.
- **Palette tools** (`edit_palette`): `split` (CO-10) inserts a copy of the thread right after it
  and moves `ids` (default: the selected objects of that slot, else its later colour blocks) to
  it, colorways and needles copied; `shuffle` (CO-11) moves the used threads to other used slots
  (a random cyclic permutation, so every colour changes) in the palette or `colorway`; `convert`
  (CO-06 "Replace the threads") sets every used thread to the nearest `chart` thread (palette +
  `settings.thread_chart`, or a colorway).
- **Needle map** (CO-14, machines with more than one needle — the design's machine, a custom
  machine wins): `needles` writes `settings.needles` (per palette slot, 0 = unassigned, ≤ the
  machine's needles); `suggest_needles` is the app's "least rethreading": threads already on the
  machine (`loaded`, per needle; the app keeps that per machine, the tools get it as an argument)
  stay (same brand + code, else ΔE00 < 2 and name), new ones go to empty needles, then to needles
  whose thread is not needed; slots with the same thread share a needle; reports `rethread`,
  `kept`, `overflow`; `apply: false` only reports.
- **Thread usage** (`get_stats`): the engine's per-slot model (docs/engine/engine.md §6b), names
  in the colorway's threads; the shopping list follows the app's `shoppingList`.
- **Outputs** (`export_design`): machine files via `export_with` (`ExportOptions.colorway`,
  needles written where the format stores them); SVG / DXF via `export_vector` (appliqué pieces
  without appliqué objects are an error from the engine); PDF via `Engine::report` without logo or
  mock-up (company / customer / notes / page / units / language / sections as `ReportRequest`).
  Reading a report is pointless for a model, so without file access only a summary comes back.
- **Charts** are session state (`Engine::set_user_charts`, D-51): the tools list and use the
  charts the app registered (`list_catalog`, `convert`, `edit_colorways add chart`, `open_file
  thread_chart`, `thread_chart` setting) but cannot add or edit them.
- **Reverse sewing direction** (`shape_objects op reverse`, SQ-13): as `direction.ts` — lines
  and satin lines run the other way (handles swapped, a closed path keeps its first node, open
  pieces sewn in reverse order), satin columns reverse both rails and the rungs, areas swap their
  entry / exit pins or, without pins, get the points where their stitches start and end now as
  pins the other way round.

### 5c. Waves K4 / K5: lettering, layout and decorative work (D-54…D-62)

Mirrors `packages/ui/src/lettering/*`, `hooping/*` and `decor/*`; every edit is one undo step with
the app's label where it has one ("Auto layout (3 hoopings)", "Repeat (4 hoopings)", "Mirror
symmetry", "Wreath", "Array", "Change linked copies", "Unlink copies", "Branch", "Redwork route",
"Remove branching", "Apply style “Dense”", "Make motif", "Edit name list", "Stamp",
"Convert text to objects", "Split object", "Batch appliqué").

- **`set_params` keys** (`params_k45.rs`, hooked into `apply_params`):
  - text: `vertical`, `letter_order` (auto, left_to_right, centre_out), `placeholder` (roster
    column, null = plain text), `alternate_threads` (palette indices), `border` (null / `{}` =
    satin 1.5 mm, 1 mm away / `{stitch run|bean|satin, width 0.5–10, offset 0–20, thread}`,
    partial objects keep the other values), `shadow` (null / `{}` / `{offset [dx, dy] ±20,
    stitch fill|run, thread}`), `glyph_overrides` (merged by letter index — letters counted
    without line breaks — `{index, offset, rotation_deg ±360, scale 0.2–5, thread}`,
    `reset: true` removes one, `[]` resets all);
  - every object: `guide` (OS-13), `envelope` (the app's 12 presets from
    `lettering/envelope.ts`, also `{top, bottom}` cubic curves as box fractions, null removes;
    not on imported stitches), `pins` (`[{at: [x, y] design mm, kind trim|stop|tie_off}]`, the
    full list);
  - fill (closed shapes): `radial_centre` (`[x, y]` design mm or `true` = the shape's centre, null
    = off), `guide_curves` (≤ 2 polylines), `texture` (null / `{}` = diamond 8 mm / `{pattern,
    scale 1–100, angle_deg}`), `stamps` (closed polylines), `split_lines` — given in design mm,
    stored in shape coordinates (inverse transform) like the app;
  - appliqué: `fabric` (null / `#rrggbb` / `{color, name}`);
  - motif_run: `motif`, `size` 1–100, `spacing` 0–50, `flip`, `alternate`, `repeats` 1/3;
    motif_fill: `motif`, `size`, `spacing_x` / `spacing_y` 0.5–200 (`spacing` sets both),
    `row_offset` 0–1, `angle_deg`, `repeats` 1/3. Motif / pattern names are resolved to ids
    ("leaf" → `builtin:leaf`, a design motif's name → its id); unknown ids and palette indices
    the design lacks are refused (`resolve_refs`, run after every params change).
- **Roster** (`edit_roster`): columns = the roster's plus the texts' placeholder columns (the
  app's `rosterColumns`), rows padded to them; ≤ 20 columns, ≤ 2000 rows, cells ≤ 200 chars;
  a note names columns no text uses. `export_design roster` writes one file per row or all rows
  in one file (`export_roster`).
- **Text to objects / split / appliqué batching** run the engine operation on the live engine
  (it applies its own single undo step) and return the exact difference as the command, with the
  engine's label — so replaying it (the assistant's proposal) gives the same design.
- **Font facts**: `list_catalog fonts` with `font` → `Engine::font_info` (recommended height
  range, characters, kind, category, licence); `add_text` notes a height outside the range.
- **Hoopings** (`edit_hoopings`, port of `hooping/layout.ts`): `auto` covers the box of the
  visible stitched objects with a grid of hoop fields (field − 1 mm margin) overlapping by
  `settings.hooping.overlap + 10` mm, spread evenly, cells without stitch positions dropped
  (≤ 20 000 sampled), hoop tried at 0° / 90° and as rectangles inside oval hoops — fewest
  hoopings win, then no rotation, then more slack. `add` places the next hooping beside the last
  (or on the design), `repeat` (HO-11) makes `count` 2–30 copies along `direction` every `step`
  (default: the fields overlap like the auto layout). Placements are rounded to 0.01 like the app.
  Each call returns the plan: per hooping stitches, colours and the box of its parts, the number
  and box of uncovered areas (export needs none) and warnings.
- **Linked copies** (`edit_links`, port of `decor/links.ts`): copies are clones named "<name>
  copy k", placed with `kasnak_engine::links::copy_from` / `link_placements`, inserted right
  after the source (or its last copy), at most 200 per link; defaults as the app (mirror across
  the hoop centre line when the objects are on one side, else beside them; wreath of 6 around the
  hoop centre, or below the objects when they cover it; array 2 × 2 spaced by the size + 5 mm). A
  source that already has a link gets the new kind (copies added or removed). **Link followers**
  run on every commit (port of `withLinkFollowers`): a copy edited on its own is unlinked (its
  slot becomes the nil id, reported in the changes), a thread-only change keeps the link with
  `sync_thread: false`, and moving / turning the source together with all its copies moves the
  link (unlinks when the link cannot express it).
- **Branching / redwork** (`edit_groups`): members = the given visible, non-guide objects in
  sewing order; branch needs two, redwork at least one plain single running line; members leave
  their old units (units left too short are dropped).
- **Styles** (`edit_styles`): `save` = `styleFromObject` (shape-bound fill values dropped; not
  text / manual stitches) into `Design::styles`; `apply` = `applyStyleTo` (keeps satin width /
  centre line / angle, area stitch angles, fill radial / guides / stamps / split lines; text only
  takes underlay and lock stitches; objects whose shape cannot take the type are skipped); the
  five starter styles of `decor/styles.ts` are available by name.
- **Motifs** (`edit_motifs`): `from_object` = `Engine::motif_from_object` (kind pattern rescaled
  like the app's `asPattern`), added with `SetMotifs`; `delete` refuses a motif objects use.
  `stamp` (`shape_objects`) presses the other objects (paths, else their outlines) into the fill
  as stamps and removes them unless `keep`.
- **Design settings**: `basting`, `basting_margin` (1–30, the hooping panel's range), `hooping`
  (overlap 0–10, prefer_edges, registration_marks, baste_each), `lace` (on: a note suggests the
  lattice stitch; the app's "New fills" choice is a UI preference).
- **Validation**: positions of every warning; lace warnings point at the objects around the spot
  and suggest the lattice.


### 5d. Wave Z: review, measurement and safer calls (D-66, D-67)

- **Strict arguments**: a tool called with an argument it does not take is refused with the list
  of arguments it does take (`add_shape does not take widht; it takes: …`); the existing aliases
  still work. Every tool declares `read_only`.
- **`terse: true`** on every tool that changes the design: the answer is only
  `{ok, changed, added, added_names, new_issues}` (problems new since before the call; hidden
  ones left out).
- **`batch`**: several calls in one, all or nothing, one undo step. A string argument that is
  exactly `$N` or `$N.path` (keys and list positions joined by dots, e.g. `"$0.added.0"`) is
  replaced by step N's result; `"$$…"` is a literal `$…`. A failure reads "step N (tool) failed,
  nothing was applied: …". `batch`, `undo`, `redo`, `open_file` and `save_design` cannot run
  inside a batch.
- **`review_design`** (read only): problems by severity (hidden ones counted), stats, stitch
  metrics and the three biggest time savers a Simplify dry run finds.
- **`measure_stitching`** (read only; `before` = an earlier result → what changed and a verdict
  same / better / worse / mixed) and **`get_cuts`** (every trim with where and why), from
  `kasnak-measure` (docs/quality/benchmark-method.md).
- **`simplify_design`** (`dry_run`), **`make_swatches`**, **`hide_issue` / `unhide_issue`**
  (`Design.hidden_issues`), **`set_check_limits`** (a built-in machine is first copied into the
  design as "<model> (custom)").
- `run_validation` marks and counts hidden issues.
- **Canvas comments:** notes pinned on the canvas (`Design.comments`, never sewn). The design
  summary lists the open ones (number, object or place, text; "(yours)" for the assistant's), so the
  assistant notices requests such as "make this brighter" on an object; `list_comments`,
  `add_comment` (also `reply_to`) and `resolve_comment` read and answer them.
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
| run (K2) | passes 1–9; style plain / back / stem / blanket / alternating / handmade with stem_width 0.5–4 [1.2], tooth_length 0.5–12 [2.5], tooth_spacing 0.5–12 [2.5], flip, every 2–6 [2], randomness 0–1 [0.5] (a parameter of another style → error naming the style) |
| satin (K2) | spacing up to 5 (> 1 mm = open zigzag, OS-07), auto_spacing, pull_comp_sides [A, B] 0–1 (null = linked), push_comp 0–1 (null = automatic), corner fan / mitre / cap / overlap, layers 1–5, along, keep_long |
| fill (K2) | random_offset 0–1 |
| fill + satin | rough_edge: null (clean), {} (defaults), {amount 0.2–10, randomness 0–1, sides both / a / b}; partial objects keep the other values. density_profile: 2–8 stops [at 0–1, factor 0.5–4], `{stops}` or presets fade_out / fade_in / light_middle (as the panel); null = even |
| applique (K2) | cover satin / blanket / triple_run / none, cut_line |
| stipple | spacing 1–15 [2.5], stitch_length 1–5 [2], repeats 1 / 3 |
| cross | cell 1–15 [2.5], repeats 1–2, coverage 0.1–1 [0.5], design_grid |
| open_fill | pattern zigzag / comb / parallel / grid / coil / concentric / string, angle_deg, spacing 0.8–15 [2], stitch_length 1–12 [3], trapunto |
| every object | connector auto / trim / travel / stop, remove_overlaps, visible, locked, name (≤ 60), angle_lines ≤ 32 lines [x1, y1, x2, y2] in design mm (stored in shape coordinates; closed fill / satin / contour shapes and satin columns; [] clears); lock stitches tie_in, tie_off, lock_style run_back / back_and_forth / triangle / none, lock_length 0.3–2, lock_count 1–8, tie_off_style / tie_off_length / tie_off_count (null = same as the tie-in) |
| design | travel_length 1–5; custom hoop 20–1500 mm (out of range → error, not clamped); custom fabric spacing_factor 0.7–1.6, pull_comp_add 0–0.6, underlay light / standard / strong |
| motif_run (K5) | motif, size 1–100 [6], spacing 0–50 [1], flip, alternate, repeats 1 / 3 |
| motif_fill (K5) | motif, size 1–100 [6], spacing_x / spacing_y 0.5–200 [8], row_offset 0–1 [0.5], angle_deg, repeats 1 / 3 |
| fill (K5) | radial_centre, guide_curves ≤ 2, texture scale 1–100 [8], stamps / split_lines ≤ 200 |
| text (K4) | border width 0.5–10 [1.5], offset 0–20 [1]; shadow offset ±20 [0.8, 0.8]; glyph override offset ±100, rotation ±360, scale 0.2–5; letter_order auto / left_to_right / centre_out |
| layout (K5) | basting_margin 1–30 [5]; hooping overlap 0–10 [2]; repeat count 2–30; wreath 2–72 [6]; array rows / cols 1–30 (≤ 200 copies); roster ≤ 20 columns, ≤ 2000 rows |

New-kind ranges follow the properties panel (`paramDefs.ts`, its typed limits). Fractions accept
percentages (`30`, `"30%"` → 0.3, noted).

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
(text objects add text/height/weight; hidden/locked flags; group, non-auto connector,
remove_overlaps, angle-line count; non-default K2 parameters such as a run style, satin
auto_spacing / layers, rough_edge, density_profile), the groups (short id, name, object count,
parent; max 40) and guides, and the selection. The first line names the machine (a custom machine
with its brand, model and needles), the fabric (a custom fabric by name) and its colour, and the
hoop (a custom hoop with its name, size and shape); colorways (index, name, threads changed, fabric;
max 20) and the needle map get one line each; a design with older stitch defaults gets one line
pointing at `update_defaults` (only when asked), non-default start / end points and travel length
one more. Bounds come from geometry (no stitch generation); text bounds are estimated (0.6 ×
height per character).

The guide (`instructions()`) has two short K1/K2 paragraphs: the new stitch types and parameters,
and the arranging / shaping tools with the top-object rule, and a four-line K3 "Production"
paragraph (colorways, palette tools and needles, thread usage, exports / reports / custom machine),
and a K4/K5 "Lettering, layout and decorative work" paragraph (text effects and font range, names
list, hoopings, guides / pins, linked copies, branching, motifs, fill options, styles, lace).

K4/K5 in the context: object records add `guide`, `envelope` (preset), `pins`, `text_effects`,
`placeholder`, `fill_effects`, `link` ("copy 2 of 1a2b3c4d (mirror …)") and `branch`; design lines
for basting / lace, hoopings (max 12), the roster (columns, rows), links, sewing units, styles and
motifs (only when the design has them).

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
- `tests/k1_k2.rs` (waves K1/K2): every new tool and op — result, **exactly one undo step**, the
  undo label equal to the command label, the returned command replaying exactly, undo/redo — for
  K2 parameters (run styles, satin / fill / appliqué effects, object keys, lock stitches, angle
  lines in design mm ↔ shape coordinates), new kinds and presets, paste stitch settings, all 14
  `shape_objects` ops (areas checked, top-object rule, frames kept, skipped reasons), groups
  (nesting, ungroup one level, hide / lock), guides, palette, sewing-order moves / colour blocks /
  click order, copies / step and repeat with groups, make same size, mirror line, rotate to fit,
  rings and rounded rectangles, select same, custom hoops surviving machine changes, custom
  fabrics, start / end / travel length / update defaults, `new_design` clearing groups and guides,
  and a whole K1/K2 session replaying as one batch (the assistant's proposal);
- unit tests in `params.rs` (style keys in any order, satin K2 keys, percentages, locks, presets);
- `tests/k3.rs` (wave K3), same one-step / label / replay checks: every colorway op (incl. the
  chart colorway and make_main), colorways and needles following remove_unused, split / shuffle /
  convert (palette and colorway), needle map set and suggestion (kept thread, `apply: false`,
  single-needle refusal), custom machine (safe ranges, fitting hoop, listed, selected by name,
  removed) and fabric colour, reverse direction (line, pinned area, area from its stitches), thread
  usage and the shopping list, exports in a colorway (PES bytes differ), SVG / DXF outlines /
  stitches / appliqué pieces, PDF worksheet / approval / placement (summary without files, a
  `%PDF` file with them), machine-file import options with the import report, user charts in the
  catalog / conversion / convert, and a K3 session replaying as one batch; unit tests in
  `followers.rs` and `production.rs` (derangement, needle suggestion);
- `tests/k4_k5.rs` (waves K4 / K5), same one-step / label / replay checks: the tool definitions
  serialise and read back unchanged and carry every K4/K5 key, op and kind; text effects set and
  removed (value round trip through `get_object`), refused bad thread / letter / preset references;
  `add_text` with effects and the font-range note, font facts and envelope presets in the
  catalog; roster set / remove / add / clear and roster export per name / combined; text to
  objects, split at a point, appliqué batching; auto hoopings of a 280 mm design in a 100 mm hoop
  (plan without uncovered areas, hooping preview PNG, one file per hooping), update / remove /
  repeat / clear; basting / hooping settings / lace with clamping; lace warnings with positions and
  the lattice fix; fill options in shape coordinates, pins, guides, stamps, appliqué fabric;
  mirror / wreath / array links, a source edit reaching the copy, a copy edit unlinking it,
  update / unlink / remove copies; branch / redwork / unbranch; styles save / apply (starter and
  design) / rename / delete; motifs from an object (motif and pattern), used by a motif run,
  refused delete while used; motif kinds and the lattice preset; unit tests in `params_k45.rs`
  (presets, shape coordinates, effect merging), `hoopings.rs` (the app's layout test cases) and
  `decor.rs` (link followers, starter styles);
- `cargo check -p kasnak-tools --target wasm32-unknown-unknown`.

`cargo test -p kasnak-ai` (no network, no real keys):
- unit tests per module: request bodies and response parsing for each protocol, schema
  sanitising, base-URL normalisation, error mapping, fallback parser, the tool session
  (flattened commands replay exactly, tools not for the assistant are refused; embedded-font text
  converts to objects and has font facts only in a session given the document's assets, and
  the proposal replays on the document);
- `tests/mock_providers.rs`: a `std::net::TcpListener` mock server records requests (method,
  path, headers, JSON body) and replays scripted answers: full tool loops for OpenAI, Anthropic and
  Gemini ("make the selected object satin" → proposal → `Engine::apply` → one undo step),
  invalid tool arguments returned to the model, `Send` futures incl. `assistant_turn_with_assets`, text-protocol fallback after a "does not support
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
  if generation fails the model gets an error result (also while the stitch team finishes the
  generators of the K2 kinds and parameters — the tools only edit the design).
- No cost estimate (only tokens); prices differ per provider/model.
- K1/K2: the tools cannot change the app's selection ("select same" returns ids), see the app's
  "My hoops / My fabrics" libraries, or know the fabric colour shown in the app (`fabric_color`,
  default natural). Not offered as tools (use `apply_command` or the app): editing the corner radius
  of an existing rounded rectangle, continuing a line (IN-13), triple manual stitches (IN-12),
  shaping text (convert it first: `shape_objects text_to_objects`). `shape_objects` labels and
  change lines are English.
- K3: user thread charts, machine threading (`ui.needleLoads`), report settings (company, logo),
  the approval mock-up, export sets and the design library are app state the tools cannot see;
  reports are made without logo and mock-up. Shuffle is random (the AI proposal records the
  result, so replay is exact). The conversion table from the design uses the nearest thread by
  CIEDE2000 without the app's ΔE76 pre-selection (same result, all threads compared). Not offered:
  batch conversion and the library (desktop host services), "use as default for new objects"
  (an app preference), "My stash" editing.
- K4/K5: the app's own libraries are UI preferences the tools cannot see — "My motifs", "My
  styles" (the tools use the design's motifs / styles, the built-in motifs and the five starter
  styles), the hooping panel's "hoop for new hoopings" (the tools use `hoop` or the design's hoop),
  the lace mode's "New fills" choice (set `lattice` per object). The in-app assistant reads
  **embedded** fonts only when the app passes the assets (`assistant_turn_with_assets`); with
  plain `assistant_turn`, `text_to_objects` / font facts of an embedded font fail there.
  Guide curves, stamps and split lines are given as polylines (no Bézier handles); `pins` and
  `glyph_overrides` are edited as lists (no single-pin move); custom envelope curves are accepted
  but the schema lists only the presets. A design motif named like a built-in one ("Leaf") is
  referenced by its id. Not offered: the two-colour blend (FS-18), roster import from a file (give
  `rows`), the hooping mode / view / template grid (UI state), letter handles (use
  `glyph_overrides`).
