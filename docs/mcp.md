# Kasnak and AI apps (MCP)

Kasnak speaks the **Model Context Protocol (MCP)**, the open standard AI apps use to call tools.
With it, Claude Desktop, Claude Code, Cursor, VS Code and any other MCP client can look at and
edit embroidery designs in Kasnak: list objects, change stitch types and threads, add shapes and
lettering, reorder, validate, render a preview, export — the same tool set the built-in
assistant uses (`kasnak-tools`, PLAN.md D-32).

Two ways to use it:

| Mode | What the AI works on | How |
|---|---|---|
| **Live (desktop app)** | The document open in the Kasnak window. Every tool call is one undo step; the window refreshes immediately. | Turn MCP on in Kasnak's Settings, then connect your AI app (stdio bridge `kasnak-mcp --app`, or the local HTTP URL + token). |
| **Headless** | Its own design in memory, plus file tools (open/save/export by path). No app needed. | Run `kasnak-mcp` as a stdio server. |

MCP is **off by default** (privacy, PLAN.md §11.4). Nothing is sent anywhere by Kasnak: the AI
app runs on your computer and calls Kasnak locally; what that AI app sends to its own provider is
governed by that app.

## Privacy and security model

- **Off until you enable it.** The desktop app starts its MCP server only after you turn it on.
- **This computer only.** The server listens on `127.0.0.1` (loopback). Other machines on the
  network cannot connect; connections from non-loopback addresses are dropped.
- **Access token.** Every HTTP request needs `Authorization: Bearer <token>` (256-bit random,
  compared in constant time). Wrong or missing token → `401`. *Regenerate token* in the app
  invalidates the old one at once (all sessions end).
- **Web pages are blocked.** A request with an `Origin` header that is not a local origin
  (`http(s)://localhost|127.0.0.1|[::1]` on any port) gets `403`, and the `Host` header must
  name this machine (protects against DNS rebinding). The server sends no CORS headers, so
  browsers cannot read its answers. Requests without `Origin` (local tools) are fine.
- **Limits.** Request bodies up to 16 MiB (`413` beyond), at most 32 connections and 64
  sessions, slow clients time out.
- **The connection file** `<config dir>/org.kasnak.desktop/mcp.json` (`{"url","token","pid"}`)
  exists only while the app's MCP server runs; it lets `kasnak-mcp --app` find the app. It is
  in your user profile (owner-only permissions on macOS/Linux). The bridge only ever sends the
  token to a loopback URL.
- **Every change is undoable.** Each mutating tool call is exactly one undo step in the app.
  Tools that may remove content (`delete_objects`, `new_design`, …) are marked
  `destructiveHint`, read-only tools `readOnlyHint`, so clients can ask before running them.
- **File tools** (`open_file`, `save_design`, export by path) are offered only by the
  headless server (and only when the app enables them); the live app server leaves them off by
  default.
- The app shows the most recent tool calls (time, tool, success, undo label) so you can see what
  an AI app did.

## Enable it in the app

Settings → AI → **Let AI apps use Kasnak (MCP)** (desktop team owns the exact wording). The
panel shows the URL (e.g. `http://127.0.0.1:47123/mcp`), the token, ready-to-paste
configurations for common clients, *Regenerate token*, and the recent activity. Turning it off
stops the server and removes the connection file.

## Client setup

`kasnak-mcp` ships next to the Kasnak executable (Windows: `C:\Program Files\Kasnak\kasnak-mcp.exe`
for an install for everyone, `%LOCALAPPDATA%\Programs\Kasnak\kasnak-mcp.exe` for one just for you).
`kasnak-mcp --print-config` prints all snippets below with the real path, URL and token.

### Claude Desktop

Claude Desktop starts local servers over stdio, so use the bridge. Edit
`claude_desktop_config.json` (Settings → Developer → Edit Config):

```json
{
  "mcpServers": {
    "kasnak": {
      "command": "C:\\Program Files\\Kasnak\\kasnak-mcp.exe",
      "args": ["--app"]
    }
  }
}
```

Restart Claude Desktop. Start Kasnak (with MCP on) before or after — if the app is not running
when Claude starts the bridge, the bridge exits with a clear message; if the app restarts later
the bridge reconnects by itself.

### Claude Code

Over HTTP (direct, no bridge):

```sh
claude mcp add --transport http kasnak http://127.0.0.1:47123/mcp --header "Authorization: Bearer <token>"
```

Or via the stdio bridge (survives token/port changes because it reads the connection file):

```sh
claude mcp add kasnak -- "C:\Program Files\Kasnak\kasnak-mcp.exe" --app
```

### Cursor, VS Code and other clients

Streamable HTTP clients need the URL and the header:

```json
{ "mcpServers": { "kasnak": { "url": "http://127.0.0.1:47123/mcp",
  "headers": { "Authorization": "Bearer <token>" } } } }
```

VS Code (`.vscode/mcp.json`) uses `{"servers": {"kasnak": {"type": "http", "url": …, "headers": …}}}`.
Clients that only start stdio servers use the command `kasnak-mcp --app`.

### Headless (no app)

```json
{ "mcpServers": { "kasnak-headless": { "command": "kasnak-mcp", "args": ["--design", "C:\\designs\\logo.kas"] } } }
```

`kasnak-mcp` without `--app` serves its own engine over stdio with the file tools, so an agent can
open a `.kas`/SVG/machine file, edit it and save or export it — handy for scripting and CI.
`--design FILE` opens (`.kas`) or imports (SVG, machine files) a file first; `--no-files` turns
the file tools off. `kasnak-mcp --http PORT [--token T]` runs the same headless server over HTTP
(`PORT 0` = any free port; prints `{"url","token"}` on stdout).

## What the server offers

- **Tools:** everything in `kasnak_tools::definitions` (with `render_preview`, since MCP
  clients accept images): `list_objects` (also "select same"), `get_object`, `get_design`,
  `set_stitch_type` (also "paste stitch settings"), `set_params`, `set_thread`, `reorder`
  (also move one step / to start / end, colour blocks, click order), `add_text`, `add_shape`
  (also rounded rectangles and satin rings; text with effects at creation), `transform` (also
  duplicate / step and repeat, make same size, mirror across a line, rotate to fit),
  `delete_objects`, `auto_sequence`, `set_design_settings` (also custom machine / hoop / fabric,
  fabric colour, start / end point, travel length, update to current defaults, basting,
  multi-hooping settings, free-standing lace), `list_catalog` (also the user's thread charts,
  conversion tables, font size ranges, motifs and fill patterns, styles, envelope presets),
  `import_svg`, `digitize_image` (a picture becomes embroidery), `shape_objects` (weld, subtract, intersect, divide, combine, break apart,
  outline / offset, simplify, close path, remove / fill holes, knife, knockdown, reverse
  direction, text to objects, imported stitches to objects, split at a point, batch appliqués, stamp into a fill),
  `edit_groups` (also branching / redwork units), `edit_guides`, `edit_palette` (also split
  thread, shuffle colours, convert to a chart, needle map and suggestion), `edit_colorways`,
  `edit_hoopings` (auto layout, add / move / turn / remove, repeat for borders, plan),
  `edit_roster` (names list), `edit_links` (mirror / wreath / array copies that follow their
  source), `edit_styles` (named stitch styles), `edit_motifs` (motifs and fill patterns from
  objects), `apply_command`, `new_design`, `undo`, `redo`, `run_validation` (with positions;
  lace warnings; `fixes` = the calls that clear the problems, for `batch`), `get_stats` (also thread usage and a shopping list), `export_design` (any
  colorway; also SVG / DXF vectors, PDF worksheet / approval / placement reports, one file per
  name of the roster or per hooping), `render_preview` (also one hooping), and headless/file mode
  `open_file` (also machine-file import options and the import report), `save_design`; wave Z adds `batch`, `review_design`,
  `measure_stitching`, `get_cuts`, `simplify_design`, `make_swatches`, `hide_issue`, `unhide_issue`
  and `set_check_limits`, strict arguments and `terse` answers (`docs/ai.md` §5d); defaults v6 adds
  `reduce_thread_stacks` (the `thread_stack` issue's fix) and canvas comments add `list_comments`,
  `add_comment` and `resolve_comment` — 49 tools headless. Every wave K1…K5 edit the app offers is one call
  and one undo step (`docs/ai.md` §5a, §5b, §5c); text effects, envelopes, pins, guides, motif
  and fill options are `set_params` keys. New tools appear automatically: the server and
  WebMCP list `kasnak_tools::definitions`.
  Results are text (compact JSON plus "Changes:" lines) and, for previews, PNG image content.
  Tool failures come back as results with `isError: true` and a message for the model;
  unknown tools and malformed requests are JSON-RPC errors.
- **Resources:** `kasnak://design` (design JSON), `kasnak://design/summary` (compact summary
  incl. selection), `kasnak://design/preview.png` (768 px PNG).
- **Instructions:** `kasnak_tools::instructions()` (units, coordinates, stitch types, safe
  ranges) plus a short MCP note; clients show these to the model.
- **Selection:** in the live app, "this object" means the objects selected in the window.

## Protocol details (for developers)

- JSON-RPC 2.0, MCP revisions `2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05` (the
  client's version is echoed if supported, else the newest is offered). Methods: `initialize`,
  `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/read`,
  `resources/templates/list` (empty), `prompts/list` (empty), `logging/setLevel` (accepted).
  Batches are accepted. No subscriptions or list-changed notifications.
- **stdio:** one JSON message per line (UTF-8, `\n`), nothing else on stdout; logs on stderr.
  `tools/call`, `resources/read` and batches run one after the other in arrival order (so
  pipelined calls see each other's changes); `ping`, lists and `initialize` are answered at once,
  even while a slow tool runs.
- **Streamable HTTP:** single endpoint `/mcp`. `POST` → `application/json` reply or `202` for
  notifications; `initialize` returns `Mcp-Session-Id`, which later requests must send (missing
  → `400`, unknown/expired → `404`); `DELETE` ends a session (`204`); `GET` → `405` (no
  server-initiated stream). An `MCP-Protocol-Version` header with an unsupported value → `400`.
- **Bridge (`--app`):** reads the connection file, checks the app is reachable, then forwards
  each stdin line as one `POST` (one at a time, in order) and writes the reply as one line (SSE
  replies are unpacked); stdin EOF ends the session with `DELETE`. It
  remembers the client's `initialize`; after connection loss, `401` or `404` it re-reads the
  connection file, re-initializes and retries once. Still failing → JSON-RPC error `-32000`
  with instructions.
- **Library (`crates/kasnak-mcp`):** `EngineAccess` (host hook: `with_engine`, `selection`,
  `changed`), `SharedEngine`, `start_http`/`HttpServer` (`url`, `token`, `set_token`,
  `activity`, `stop`, `shutdown`), `serve_stdio`, `bridge_stdio_to_http`,
  `bridge_stdio_to_app`, `generate_token`, `connection_file` (+ `read/write/remove`),
  `client_snippets`. `changed(revision, label, tool)` runs after every call that changed the
  engine revision (a command, or undo/redo/open/new without one), after the engine was
  released, on a worker thread.
- **Implementation choice:** the protocol is implemented directly on `hyper`/`tokio` rather
  than the `rmcp` SDK: the surface is small, the bridge needs raw message forwarding, and the
  HTTP security rules live in one module (`http.rs`).

## Troubleshooting

| Symptom | Fix |
|---|---|
| `kasnak-mcp --app`: "Kasnak is not running, or its MCP server is off" | Start Kasnak, turn MCP on in Settings, restart the AI app (or just retry: a running bridge reconnects). |
| HTTP client gets `401 Unauthorized` | The token is wrong or was regenerated: copy the current snippet from Kasnak's settings. The stdio bridge picks up new tokens automatically. |
| `403 Forbidden` | The request came from a web page (non-local `Origin`) or used a non-local host name. Use `http://127.0.0.1:<port>/mcp`. |
| `404` after the app restarted | The session expired; the client must initialize again (reconnect it). The bridge does this itself. |
| Port already in use | Choose another port in Kasnak's settings (or `0` for any free port). |
| Nothing happens in Claude Desktop | Check its MCP log (Settings → Developer). `kasnak-mcp` writes diagnostics to stderr, which ends up there. |
| Headless: the file tools are missing | Do not pass `--no-files`; file tools exist only in headless mode or when the app enables them. |

## Known gaps

- No resource subscriptions / `notifications/resources/updated` (clients re-read resources or
  call `get_design`/`render_preview`).
- No server-initiated SSE stream (`GET /mcp` → 405); every reply is plain JSON.
- HTTPS is not offered (loopback only); the bridge speaks plain `http://`.
- WebMCP (browser edition) is implemented by the web team in `kasnak-wasm`, not here.
