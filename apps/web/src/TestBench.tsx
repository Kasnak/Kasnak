// Engine test bench: a small page that exercises every EngineApi call against the real WASM
// engine (shapes via apply, stats/validate, canvas preview, hit testing, open/save/export,
// autosave + recovery). Shown until @kasnak/ui's KasnakApp is wired in; afterwards at `?bench`.

import { useCallback, useEffect, useMemo, useRef, useState, type MouseEvent } from 'react';
import {
  FORMATS,
  type Design,
  type DesignStats,
  type DocState,
  type EngineApi,
  type Format,
  type MachineProfile,
  type ObjectId,
  type PatternData,
  type RecoveryInfo,
  type Warning,
} from '@kasnak/engine-api';
import { bounds, decode, drawStitches, fit, toScreen, toWorld, type Decoded, type View } from './bench/draw';
import { SAMPLES, sampleObject, slot, type SampleKind } from './bench/shapes';
import './bench/bench.css';

interface Snapshot {
  state: DocState;
  design: Design;
  pattern: PatternData;
  decoded: Decoded;
  stats: DesignStats | null;
  warnings: Warning[];
  ms: number;
}

const OPEN_EXTENSIONS = ['kas', 'dst', 'pes', 'jef', 'vp3', 'exp', 'svg'];

function errorText(e: unknown): string {
  if (e instanceof Error) return e.name && e.name !== 'Error' ? `${e.name}: ${e.message}` : e.message;
  return String(e);
}

function fileBase(design: Design | undefined): string {
  const n = design?.meta.name?.trim() || 'Untitled';
  return n.replace(/[\\/:*?"<>|]+/g, '_');
}

export function TestBench({ engine }: { engine: EngineApi }) {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [machines, setMachines] = useState<MachineProfile[]>([]);
  const [selected, setSelected] = useState<ObjectId | null>(null);
  const [overlay, setOverlay] = useState<Decoded | null>(null);
  const [log, setLog] = useState<{ id: number; text: string; error: boolean }[]>([]);
  const [busy, setBusy] = useState(false);
  const [format, setFormat] = useState<Format>('dst');
  const [showJumps, setShowJumps] = useState(false);
  const [recovery, setRecovery] = useState<RecoveryInfo | null>(null);
  const [png, setPng] = useState<string | null>(null);
  const counter = useRef(0);
  const logId = useRef(0);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [size, setSize] = useState({ w: 600, h: 600 });

  const note = useCallback((text: string, error = false) => {
    setLog((l) => [{ id: ++logId.current, text, error }, ...l].slice(0, 12));
  }, []);

  const refresh = useCallback(async () => {
    const t0 = performance.now();
    const [state, design, pattern] = await Promise.all([engine.state(), engine.design(), engine.pattern()]);
    const ms = performance.now() - t0;
    let stats: DesignStats | null = null;
    let warnings: Warning[] = [];
    try {
      [stats, warnings] = await Promise.all([engine.stats(), engine.validate()]);
    } catch (e) {
      note(`stats/validate failed: ${errorText(e)}`, true);
    }
    setSnap({ state, design, pattern, decoded: decode(pattern.buffer), stats, warnings, ms });
  }, [engine, note]);

  /** Run an engine action, then refresh; errors go to the log. */
  const run = useCallback(
    async (label: string, action: () => Promise<unknown>) => {
      setBusy(true);
      try {
        await action();
        await refresh();
      } catch (e) {
        note(`${label}: ${errorText(e)}`, true);
        try {
          await refresh();
        } catch {
          // ignore
        }
      } finally {
        setBusy(false);
      }
    },
    [refresh, note],
  );

  // startup: catalogs, first snapshot, recovery offer
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const [m] = await Promise.all([engine.machines(), refresh()]);
        if (!cancelled) setMachines(m);
        const r = await engine.host.takeRecovery();
        if (!cancelled && r) setRecovery(r);
      } catch (e) {
        note(`startup: ${errorText(e)}`, true);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [engine, refresh, note]);

  // changes made outside this page (WebMCP tools, document restored after an engine crash)
  useEffect(
    () =>
      engine.onDocumentChanged?.((e) => {
        note(`Document changed (${e.source}${e.label ? `: ${e.label}` : ''})`, e.source === 'engine-restart');
        void refresh();
      }),
    [engine, refresh, note],
  );

  // autosave (debounced) after document changes
  const revision = snap?.state.revision;
  const canUndo = snap?.state.canUndo;
  useEffect(() => {
    if (revision === undefined || !canUndo) return;
    const t = setTimeout(() => {
      engine
        .saveKas()
        .then((kas) => engine.host.autosave(fileBase(snap?.design), kas))
        .catch((e: unknown) => note(`autosave: ${errorText(e)}`, true));
    }, 1500);
    return () => clearTimeout(t);
  }, [revision]);

  // selection overlay
  useEffect(() => {
    if (!selected) {
      setOverlay(null);
      return;
    }
    engine
      .objectStitches(selected)
      .then((b) => setOverlay(decode(b)))
      .catch((e: unknown) => {
        setOverlay(null);
        note(`objectStitches: ${errorText(e)}`, true);
      });
  }, [engine, selected, revision, note]);

  // canvas size
  useEffect(() => {
    const c = canvasRef.current;
    if (!c) return;
    const ro = new ResizeObserver(([entry]) => {
      const r = entry.contentRect;
      setSize({ w: Math.max(100, Math.floor(r.width)), h: Math.max(100, Math.floor(r.height)) });
    });
    ro.observe(c);
    return () => ro.disconnect();
  }, []);

  const machine = useMemo(
    () => machines.find((m) => m.id === snap?.design.settings.machine) ?? machines[0],
    [machines, snap?.design.settings.machine],
  );
  const hoop = useMemo(() => {
    if (!machine) return null;
    return machine.hoops.find((h) => h.id === snap?.design.settings.hoop) ?? machine.hoops[0] ?? null;
  }, [machine, snap?.design.settings.hoop]);

  const view: View = useMemo(() => {
    const hw = (hoop?.width ?? 100) / 2;
    const hh = (hoop?.height ?? 100) / 2;
    let r = { min: { x: -hw, y: -hh }, max: { x: hw, y: hh } };
    const b = snap ? bounds(snap.decoded) : null;
    if (b) {
      r = {
        min: { x: Math.min(r.min.x, b.min.x), y: Math.min(r.min.y, b.min.y) },
        max: { x: Math.max(r.max.x, b.max.x), y: Math.max(r.max.y, b.max.y) },
      };
    }
    return fit(r, size.w, size.h);
  }, [snap, hoop, size]);

  // draw
  useEffect(() => {
    const c = canvasRef.current;
    if (!c || !snap) return;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(size.w * dpr);
    c.height = Math.round(size.h * dpr);
    const ctx = c.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = '#fbf8f2';
    ctx.fillRect(0, 0, size.w, size.h);
    // hoop + centre cross
    if (hoop) {
      const [x0, y0] = toScreen(view, size.w, size.h, -hoop.width / 2, -hoop.height / 2);
      ctx.save();
      ctx.strokeStyle = '#c9b79c';
      ctx.setLineDash([6, 4]);
      ctx.lineWidth = 1.5;
      const rw = hoop.width * view.zoom;
      const rh = hoop.height * view.zoom;
      ctx.beginPath();
      ctx.roundRect(x0, y0, rw, rh, Math.min(rw, rh) * 0.12);
      ctx.stroke();
      ctx.restore();
      ctx.fillStyle = '#9c8a70';
      ctx.font = '11px system-ui, sans-serif';
      ctx.fillText(`Hoop ${hoop.name}`, x0 + 6, y0 - 6);
    }
    const [cx, cy] = toScreen(view, size.w, size.h, 0, 0);
    ctx.strokeStyle = 'rgba(0,0,0,0.12)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(cx - 8, cy);
    ctx.lineTo(cx + 8, cy);
    ctx.moveTo(cx, cy - 8);
    ctx.lineTo(cx, cy + 8);
    ctx.stroke();
    const threads = snap.pattern.threads;
    const lineWidth = Math.max(0.6, Math.min(2.2, view.zoom * 0.35));
    drawStitches(ctx, snap.decoded, (b) => threads[b]?.color ?? '#333333', view, size.w, size.h, {
      showJumps,
      lineWidth,
    });
    if (overlay) {
      ctx.save();
      ctx.globalAlpha = 0.9;
      drawStitches(ctx, overlay, () => '#1e88e5', view, size.w, size.h, { showJumps: false, lineWidth: lineWidth + 1 });
      ctx.restore();
    }
  }, [snap, overlay, view, size, hoop, showJumps]);

  const onCanvasClick = async (e: MouseEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const p = toWorld(view, size.w, size.h, e.clientX - rect.left, e.clientY - rect.top);
    try {
      const id = await engine.hitTest(p, 4 / view.zoom);
      setSelected(id);
    } catch (err) {
      note(`hitTest: ${errorText(err)}`, true);
    }
  };

  const add = (kind: SampleKind) =>
    run('apply', async () => {
      const n = ++counter.current;
      const palette = snap?.design.palette.length ?? 1;
      const object = sampleObject(kind, slot((snap?.design.objects.length ?? 0) + n - 1), n % Math.max(palette, 1), n);
      await engine.apply({ type: 'add_object', object });
      setSelected(object.id);
    });

  const remove = (id: ObjectId) =>
    run('remove', async () => {
      await engine.apply({ type: 'remove_objects', ids: [id] });
      if (selected === id) setSelected(null);
    });

  const openFile = () =>
    run('open', async () => {
      const f = await engine.host.openFile({
        title: 'Open embroidery file',
        filters: [{ name: 'Embroidery files', extensions: OPEN_EXTENSIONS }],
      });
      if (!f) return;
      const ids = await engine.openFile(f.name, f.bytes);
      note(`Opened ${f.name}: ${ids.length} object(s)`);
    });

  const saveKas = () =>
    run('save', async () => {
      const data = await engine.saveKas();
      const saved = await engine.host.saveFile({
        title: 'Save design',
        defaultName: `${fileBase(snap?.design)}.kas`,
        filters: [{ name: 'Kasnak design', extensions: ['kas'] }],
        data,
      });
      if (saved) {
        await engine.host.clearRecovery();
        note(`Saved ${saved.name} (${data.byteLength} bytes)`);
      }
    });

  const exportMachine = () =>
    run('export', async () => {
      const data = await engine.exportMachine(format);
      const saved = await engine.host.saveFile({
        title: 'Export machine file',
        defaultName: `${fileBase(snap?.design)}.${format}`,
        filters: [{ name: FORMATS.find((f) => f.id === format)?.name ?? format, extensions: [format] }],
        data,
      });
      if (saved) note(`Exported ${saved.name} (${data.byteLength} bytes)`);
    });

  const renderPng = () =>
    run('renderPng', async () => {
      const bytes = await engine.renderPng({ width_px: 480, height_px: 480, background: '#ffffff' });
      if (png) URL.revokeObjectURL(png);
      setPng(URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: 'image/png' })));
    });

  const acceptRecovery = (r: RecoveryInfo) =>
    run('recover', async () => {
      setRecovery(null);
      await engine.openFile(`${r.name}.kas`, r.bytes);
      note(`Recovered "${r.name}" from ${new Date(r.savedAt).toLocaleString()}`);
    });

  const declineRecovery = () => {
    setRecovery(null);
    void engine.host.clearRecovery();
  };

  // keyboard shortcuts
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === 'INPUT' || t.tagName === 'SELECT' || t.tagName === 'TEXTAREA')) return;
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === 'z' && !e.shiftKey) {
        e.preventDefault();
        void run('undo', () => engine.undo());
      } else if (mod && (e.key.toLowerCase() === 'y' || (e.key.toLowerCase() === 'z' && e.shiftKey))) {
        e.preventDefault();
        void run('redo', () => engine.redo());
      } else if ((e.key === 'Delete' || e.key === 'Backspace') && selected) {
        e.preventDefault();
        void remove(selected);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const st = snap?.state;
  const stats = snap?.stats;
  const f = engine.features;

  return (
    <div className="kb-root">
      <aside className="kb-side">
        <header className="kb-head">
          <img src="./icons/icon.svg" alt="" width={32} height={32} />
          <div>
            <h1>Kasnak Web</h1>
            <p className="kb-dim">Engine test bench · {engine.platform}</p>
          </div>
        </header>

        {recovery && (
          <div className="kb-banner" role="alert">
            <p>
              Recover unsaved design “{recovery.name}” from {new Date(recovery.savedAt).toLocaleString()}?
            </p>
            <div className="kb-row">
              <button onClick={() => void acceptRecovery(recovery)}>Recover</button>
              <button onClick={declineRecovery}>Discard</button>
            </div>
          </div>
        )}

        <section>
          <h2>Add</h2>
          <div className="kb-grid">
            {SAMPLES.map((s) => (
              <button key={s.kind} disabled={busy} onClick={() => void add(s.kind)} data-sample={s.kind}>
                {s.label}
              </button>
            ))}
          </div>
        </section>

        <section>
          <h2>Document</h2>
          <div className="kb-grid">
            <button disabled={busy || !st?.canUndo} onClick={() => void run('undo', () => engine.undo())} title={st?.undoLabel ?? ''}>
              Undo
            </button>
            <button disabled={busy || !st?.canRedo} onClick={() => void run('redo', () => engine.redo())} title={st?.redoLabel ?? ''}>
              Redo
            </button>
            <button disabled={busy} onClick={() => void run('autoSequence', () => engine.autoSequence())}>
              Auto-sequence
            </button>
            <button
              disabled={busy}
              onClick={() =>
                void run('new', async () => {
                  setSelected(null);
                  await engine.newDesign();
                })
              }
            >
              New
            </button>
          </div>
          <p className="kb-dim">
            revision {st?.revision ?? '–'}
            {st?.undoLabel ? ` · undo “${st.undoLabel}”` : ''}
          </p>
        </section>

        <section>
          <h2>Files</h2>
          <div className="kb-grid">
            <button disabled={busy} onClick={() => void openFile()}>
              Open…
            </button>
            <button disabled={busy} onClick={() => void saveKas()}>
              Save .kas
            </button>
            <select value={format} onChange={(e) => setFormat(e.target.value as Format)} aria-label="Export format">
              {FORMATS.map((x) => (
                <option key={x.id} value={x.id}>
                  {x.id.toUpperCase()} — {x.name}
                </option>
              ))}
            </select>
            <button disabled={busy} onClick={() => void exportMachine()}>
              Export
            </button>
            <button disabled={busy} onClick={() => void renderPng()}>
              Render PNG
            </button>
            <label className="kb-check">
              <input type="checkbox" checked={showJumps} onChange={(e) => setShowJumps(e.target.checked)} /> jumps
            </label>
          </div>
        </section>

        <section>
          <h2>Stats</h2>
          {stats ? (
            <table className="kb-stats" data-testid="stats">
              <tbody>
                <tr>
                  <th>Objects</th>
                  <td>
                    {stats.object_count}
                    {f.maxObjects !== null ? ` / ${f.maxObjects}` : ''}
                  </td>
                </tr>
                <tr>
                  <th>Stitches</th>
                  <td data-testid="stitch-count">
                    {stats.stitch_count.toLocaleString()}
                    {f.maxStitches !== null ? ` / ${f.maxStitches.toLocaleString()}` : ''}
                  </td>
                </tr>
                <tr>
                  <th>Jumps · trims</th>
                  <td>
                    {stats.jump_count} · {stats.trim_count}
                  </td>
                </tr>
                <tr>
                  <th>Colors · changes</th>
                  <td>
                    {stats.thread_count} · {stats.color_changes}
                  </td>
                </tr>
                <tr>
                  <th>Size</th>
                  <td>
                    {stats.width_mm.toFixed(1)} × {stats.height_mm.toFixed(1)} mm
                  </td>
                </tr>
                <tr>
                  <th>Sewing time</th>
                  <td>{Math.round(stats.estimated_seconds / 60)} min</td>
                </tr>
                <tr>
                  <th>Commands</th>
                  <td>
                    {snap?.decoded.count.toLocaleString()} ({snap ? snap.ms.toFixed(0) : '–'} ms)
                  </td>
                </tr>
              </tbody>
            </table>
          ) : (
            <p className="kb-dim">–</p>
          )}
          {snap && snap.warnings.length > 0 && (
            <ul className="kb-warnings">
              {snap.warnings.map((w, i) => (
                <li key={i} className={`kb-${w.severity}`}>
                  <code>{w.code}</code> {w.message}
                </li>
              ))}
            </ul>
          )}
        </section>

        <section>
          <h2>Objects ({snap?.design.objects.length ?? 0})</h2>
          <ul className="kb-objects">
            {snap?.design.objects.map((o) => (
              <li key={o.id} className={o.id === selected ? 'kb-sel' : undefined}>
                <span
                  className="kb-swatch"
                  style={{ background: snap.design.palette[o.thread]?.color ?? '#999' }}
                  title={snap.design.palette[o.thread]?.name}
                />
                <button className="kb-link" onClick={() => setSelected(o.id)}>
                  {o.name || o.shape.type} <span className="kb-dim">({o.stitch.type})</span>
                </button>
                <button className="kb-x" aria-label={`Remove ${o.name}`} onClick={() => void remove(o.id)}>
                  ×
                </button>
              </li>
            ))}
          </ul>
        </section>

        <section>
          <h2>Log</h2>
          <ul className="kb-log" data-testid="log">
            {log.map((l) => (
              <li key={l.id} className={l.error ? 'kb-error' : undefined}>
                {l.text}
              </li>
            ))}
          </ul>
        </section>
      </aside>

      <main className="kb-main">
        <canvas ref={canvasRef} className="kb-canvas" onClick={(e) => void onCanvasClick(e)} data-testid="canvas" />
        {png && (
          <figure className="kb-png">
            <img src={png} alt="Rendered design" width={240} height={240} />
            <figcaption>
              renderPng · <button className="kb-link" onClick={() => setPng(null)}>close</button>
            </figcaption>
          </figure>
        )}
      </main>
    </div>
  );
}
