import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Path } from '@kasnak/engine-api';
import { FRAME_MAGIC } from './frame';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
const handlers: ((event: { payload: unknown }) => void)[] = [];
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (_name: string, handler: (event: { payload: unknown }) => void) => {
    handlers.push(handler);
    return () => undefined;
  },
}));

const { createDesktopEngine } = await import('./engine');

function frame(header: unknown, payload: Uint8Array): ArrayBuffer {
  const json = new TextEncoder().encode(JSON.stringify(header));
  const padded = new Uint8Array(Math.ceil(json.length / 4) * 4).fill(0x20);
  padded.set(json);
  const out = new Uint8Array(8 + padded.length + payload.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, FRAME_MAGIC, true);
  view.setUint32(4, padded.length, true);
  out.set(padded, 8);
  out.set(payload, 8 + padded.length);
  return out.buffer;
}

describe('desktop engine (tabs)', () => {
  beforeEach(() => invoke.mockReset());

  it('attaches to the active document and scopes every call to it', async () => {
    invoke.mockResolvedValueOnce({ documents: ['a', 'b'], active: 'b' });
    const engine = await createDesktopEngine();
    expect(engine.documentId).toBe('b');
    invoke.mockResolvedValue({ revision: 1 });
    await engine.state();
    expect(invoke).toHaveBeenLastCalledWith('state', { doc: 'b' }, undefined);
    await engine.hitTest({ x: 1, y: 2 }, 0.5);
    expect(invoke).toHaveBeenLastCalledWith('hit_test', { doc: 'b', point: { x: 1, y: 2 }, tolerance: 0.5 }, undefined);
    await engine.machines();
    expect(invoke).toHaveBeenLastCalledWith('machines', undefined, undefined);
  });

  it('createDocument / activate / closeDocument', async () => {
    invoke.mockResolvedValueOnce({ documents: ['a'], active: 'a' });
    const first = await createDesktopEngine();
    invoke.mockResolvedValueOnce('c');
    const second = await first.createDocument!();
    expect(second.documentId).toBe('c');
    expect(second.host).toBe(first.host);
    expect(second.ai).toBe(first.ai);
    invoke.mockResolvedValue(null);
    await second.activate!();
    expect(invoke).toHaveBeenLastCalledWith('activate_document', { doc: 'c' }, undefined);
    await second.undo();
    expect(invoke).toHaveBeenLastCalledWith('undo', { doc: 'c' }, undefined);
    await second.closeDocument!();
    expect(invoke).toHaveBeenLastCalledWith('close_document', { doc: 'c' }, undefined);
  });

  it('raw-body calls carry the document in a header', async () => {
    invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
    const engine = await createDesktopEngine();
    invoke.mockResolvedValue('backdrop-1.png');
    const png = new Uint8Array([1, 2]);
    expect(await engine.putAsset!(png, 'çizim.png')).toBe('backdrop-1.png');
    expect(invoke).toHaveBeenLastCalledWith('put_asset', png, {
      headers: { 'x-kasnak-doc': 'd1', 'x-kasnak-name': encodeURIComponent('çizim.png') },
    });
    await engine.openFile('a.kas', png);
    expect(invoke).toHaveBeenLastCalledWith('open_file', png, {
      headers: { 'x-kasnak-doc': 'd1', 'x-kasnak-name': 'a.kas' },
    });
  });

  it('saveKas remembers document and revision for mark_saved', async () => {
    invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
    const engine = await createDesktopEngine();
    invoke.mockResolvedValueOnce(frame({ revision: 4 }, new Uint8Array([0x50, 0x4b])));
    const kas = await engine.saveKas();
    invoke.mockResolvedValue(null);
    await engine.host.saveFile({ defaultName: 'x.kas', filters: [], data: kas, path: 'C:/d/x.kas' });
    expect(invoke).toHaveBeenLastCalledWith('mark_saved', { doc: 'd1', revision: 4, name: 'x.kas' }, undefined);
  });

  it('readEmb decodes properties and the optional preview', async () => {
    invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
    const engine = await createDesktopEngine();
    const header = { title: 'Gül', author: null, subject: null, comments: 'x', hasPreview: true };
    invoke.mockResolvedValueOnce(frame(header, new Uint8Array([0xff, 0xd8, 0xff])));
    const info = await engine.readEmb!(new Uint8Array([1]));
    expect(info.title).toBe('Gül');
    expect(Array.from(info.previewJpeg!)).toEqual([0xff, 0xd8, 0xff]);
    invoke.mockResolvedValueOnce(frame({ ...header, hasPreview: false }, new Uint8Array()));
    expect((await engine.readEmb!(new Uint8Array([1]))).previewJpeg).toBeNull();
  });

  it('onDocumentChanged only reports changes of its own document', async () => {
    invoke.mockResolvedValueOnce({ documents: ['a'], active: 'a' });
    const engine = await createDesktopEngine();
    const seen: unknown[] = [];
    const stop = engine.onDocumentChanged!((e) => seen.push(e));
    await vi.waitFor(() => expect(handlers.length).toBeGreaterThan(0));
    const emit = handlers.at(-1)!;
    emit({ payload: { doc: 'other', revision: 9, source: 'mcp', label: 'x' } });
    emit({ payload: { doc: 'a', revision: 5, source: 'mcp', label: 'Add text' } });
    expect(seen).toEqual([{ revision: 5, source: 'mcp', label: 'Add text' }]);
    stop();
    emit({ payload: { doc: 'a', revision: 6, source: 'mcp', label: null } });
    expect(seen.length).toBe(1);
  });

  it('MCP api and selection', async () => {
    invoke.mockResolvedValueOnce({ documents: ['a'], active: 'a' });
    const engine = await createDesktopEngine();
    invoke.mockResolvedValue({ enabled: true });
    await engine.mcp!.setEnabled(true);
    expect(invoke).toHaveBeenLastCalledWith('mcp_set_enabled', { enabled: true }, undefined);
    await engine.mcp!.regenerateToken();
    expect(invoke).toHaveBeenLastCalledWith('mcp_regenerate_token', undefined, undefined);
    await engine.setSelection!(['id-1']);
    expect(invoke).toHaveBeenLastCalledWith('mcp_set_selection', { doc: 'a', ids: ['id-1'] }, undefined);
  });
});

describe('waves K1 / K2 (D-46)', () => {
  beforeEach(() => invoke.mockReset());

  const square: Path = {
    subpaths: [
      {
        closed: true,
        nodes: [
          { p: { x: 0, y: 0 }, kind: 'corner' },
          { p: { x: 1, y: 0 }, kind: 'corner' },
          { p: { x: 1, y: 1 }, kind: 'corner' },
        ],
      },
    ],
  };

  it('offers geometry, densityGrid and previewColors', async () => {
    invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
    const engine = await createDesktopEngine();
    expect(engine.geometry).toBeDefined();
    expect(typeof engine.densityGrid).toBe('function');
    expect(typeof engine.previewColors).toBe('function');
  });

  it('geometry calls are pure commands; only outline names the document', async () => {
    invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
    const g = (await createDesktopEngine()).geometry!;
    invoke.mockResolvedValue(square);
    expect(await g.outline(['a', 'b'])).toEqual(square);
    expect(invoke).toHaveBeenLastCalledWith('geometry_outline', { doc: 'd1', ids: ['a', 'b'] }, undefined);
    // The other calls send one JSON raw body (UTF-8 bytes), no headers.
    const lastBody = (command: string) => {
      const [cmd, body, options] = invoke.mock.lastCall!;
      expect(cmd).toBe(command);
      expect(body).toBeInstanceOf(Uint8Array);
      expect(options).toBeUndefined();
      return JSON.parse(new TextDecoder().decode(body as Uint8Array)) as unknown;
    };
    await g.boolean('subtract', square, square);
    expect(lastBody('geometry_boolean')).toEqual({ op: 'subtract', a: square, b: square });
    await g.offset(square, 1.5);
    expect(lastBody('geometry_offset')).toEqual({ path: square, distance: 1.5, join: null });
    await g.offset(square, Number.NaN, 'miter');
    expect(lastBody('geometry_offset')).toEqual({ path: square, distance: null, join: 'miter' });
    await g.simplify(square, 0.1);
    expect(lastBody('geometry_simplify')).toEqual({ path: square, tolerance: 0.1 });
    invoke.mockResolvedValue([square]);
    expect(await g.breakApart(square)).toEqual([square]);
    expect(lastBody('geometry_break_apart')).toEqual({ path: square });
    await g.divide([square, square], 0.3);
    expect(lastBody('geometry_divide')).toEqual({ paths: [square, square], overlap: 0.3 });
    const line = [{ x: -1, y: 0.5 }, { x: 2, y: 0.5 }];
    await g.knife(square, line, 0.2);
    expect(lastBody('geometry_knife')).toEqual({ path: square, line, overlap: 0.2 });
  });

  it('engine errors reach the UI as their English message', async () => {
    invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
    const g = (await createDesktopEngine()).geometry!;
    invoke.mockRejectedValueOnce('invalid input: the knife line needs at least two different points');
    await expect(g.knife(square, [], 0)).rejects.toMatchObject({
      name: 'DesktopIpcError',
      command: 'geometry_knife',
      message: 'invalid input: the knife line needs at least two different points',
    });
  });

  it('densityGrid decodes the binary frame', async () => {
    invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
    const engine = await createDesktopEngine();
    invoke.mockResolvedValueOnce(frame({ origin: { x: 1, y: 2 }, cell: 1, cols: 2, rows: 1 }, new Uint8Array([3, 0])));
    const grid = await engine.densityGrid!(1);
    expect(invoke).toHaveBeenLastCalledWith('density_grid', { doc: 'd1', cell: 1 }, undefined);
    expect(grid).toMatchObject({ origin: { x: 1, y: 2 }, cell: 1, cols: 2, rows: 1 });
    expect(grid.layers).toBeInstanceOf(Uint8Array);
    expect(Array.from(grid.layers)).toEqual([3, 0]);
  });

  it('previewColors sends raw image bytes with the options header and returns PNG bytes', async () => {
    invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
    const engine = await createDesktopEngine();
    const header = { width_px: 4, height_px: 2, palette: ['#112233'], thread_names: ['Navy'] };
    invoke.mockResolvedValueOnce(frame(header, new Uint8Array([0x89, 0x50])));
    const image = new Uint8Array([1, 2, 3]);
    const options = { max_colors: 4, crop: { x: 1, y: 2, width: 3, height: 4 }, sharpen: 0.5, thread_chart: 'madeira-polyneon' };
    const p = await engine.previewColors!(image, options);
    expect(invoke).toHaveBeenLastCalledWith('preview_colors', image, {
      headers: { 'x-kasnak-options': encodeURIComponent(JSON.stringify(options)) },
    });
    expect(p).toMatchObject({ width_px: 4, height_px: 2, palette: ['#112233'], thread_names: ['Navy'] });
    expect(Array.from(p.png)).toEqual([0x89, 0x50]);
  });

  it('new auto-digitize options and commands pass through unchanged', async () => {
    invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
    const engine = await createDesktopEngine();
    invoke.mockResolvedValue([]);
    const options = { region_mode: 'centre_run' as const, brightness: 0.2, contrast: -0.1, thread_chart: null };
    await engine.autoDigitize(new Uint8Array([1]), options);
    expect(invoke).toHaveBeenLastCalledWith('auto_digitize', new Uint8Array([1]), {
      headers: { 'x-kasnak-doc': 'd1', 'x-kasnak-options': encodeURIComponent(JSON.stringify(options)) },
    });
    await engine.digitizeBackdropRegion!({ x: 1, y: 2 }, { ...options, tolerance: 9 });
    expect(invoke).toHaveBeenLastCalledWith(
      'digitize_backdrop_region',
      { doc: 'd1', point: { x: 1, y: 2 }, options: { ...options, tolerance: 9 } },
      undefined,
    );
    const command = { type: 'set_guides' as const, guides: [{ orientation: 'vertical' as const, position: 3 }] };
    await engine.apply(command);
    expect(invoke).toHaveBeenLastCalledWith('apply', { doc: 'd1', command }, undefined);
  });
});

describe('listDocuments', () => {
  beforeEach(() => invoke.mockReset());

  it('returns every live document, active first, sharing host/ai/mcp', async () => {
    invoke.mockResolvedValueOnce({ documents: ['a', 'b', 'c'], active: 'b' });
    const engine = await createDesktopEngine();
    expect(engine.documentId).toBe('b');
    invoke.mockResolvedValueOnce({ documents: ['a', 'b', 'c'], active: 'b' });
    const all = await engine.listDocuments!();
    expect(all.map((e) => e.documentId)).toEqual(['b', 'a', 'c']);
    expect(all.every((e) => e.host === engine.host && e.ai === engine.ai && e.mcp === engine.mcp)).toBe(true);
    invoke.mockResolvedValue(null);
    await all[2].undo();
    expect(invoke).toHaveBeenLastCalledWith('undo', { doc: 'c' }, undefined);
  });
});
