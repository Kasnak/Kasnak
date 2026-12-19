// Waves K4 / K5 (and wave Z) wiring of the desktop adapter: every new call, its IPC command and
// arguments, and the binary results (converted fonts, roster / hooping files, hooping patterns).
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { encodeFrame } from './frame';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));

const { createDesktopEngine } = await import('./engine');
const { decodeNamedFiles } = await import('./frame');

const buf = (header: unknown, ...payloads: Uint8Array[]) => encodeFrame(header, payloads).slice().buffer;

async function engine() {
  invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
  return createDesktopEngine();
}

describe('K4 / K5 engine calls (desktop)', () => {
  beforeEach(() => invoke.mockReset());

  it('fonts: info, conversion (bytes), embedding through putAsset', async () => {
    const e = await engine();
    const font = { source: 'builtin' as const, name: 'kasnak-sans' };
    invoke.mockResolvedValueOnce({ name: 'Kasnak Sans', min_height_mm: 5, max_height_mm: 50, chars: ['A'], kind: 'stroke', license: 'SIL OFL 1.1' });
    expect((await e.fontInfo!(font)).name).toBe('Kasnak Sans');
    expect(invoke).toHaveBeenLastCalledWith('font_info', { doc: 'd1', font }, undefined);

    const ttf = new Uint8Array([0, 1, 0, 0, 5]);
    invoke.mockResolvedValueOnce(buf({ name: 'My Font', notes: ['licence note'] }, new Uint8Array([0x4b, 0x41])));
    const converted = await e.convertFont!('My Font.ttf', ttf);
    expect(converted.name).toBe('My Font');
    expect(converted.notes).toEqual(['licence note']);
    expect(Array.from(converted.kasfont)).toEqual([0x4b, 0x41]);
    expect(invoke).toHaveBeenLastCalledWith('convert_font', ttf, { headers: { 'x-kasnak-name': encodeURIComponent('My Font.ttf') } });

    invoke.mockResolvedValueOnce('font-0123456789abcdef.kasfont');
    expect(await e.putAsset!(converted.kasfont, 'My Font.kasfont')).toBe('font-0123456789abcdef.kasfont');
    expect(invoke).toHaveBeenLastCalledWith('put_asset', converted.kasfont, {
      headers: { 'x-kasnak-doc': 'd1', 'x-kasnak-name': 'My%20Font.kasfont' },
    });
  });

  it('text, layout, split, appliqué batching return the engine results', async () => {
    const e = await engine();
    const state = { revision: 3, canUndo: true, canRedo: false, undoLabel: 'x', redoLabel: null };
    invoke.mockResolvedValue(state);
    expect(await e.textToObjects!('t1')).toEqual(state);
    expect(invoke).toHaveBeenLastCalledWith('text_to_objects', { doc: 'd1', id: 't1' }, undefined);
    expect(await e.breakIntoColumns!('s1')).toEqual(state);
    expect(invoke).toHaveBeenLastCalledWith('break_into_columns', { doc: 'd1', id: 's1' }, undefined);
    await e.splitObjectAt!('o1', { x: 1, y: 2 });
    expect(invoke).toHaveBeenLastCalledWith('split_object_at', { doc: 'd1', id: 'o1', point: { x: 1, y: 2 } }, undefined);
    await e.batchApplique!(['a', 'b']);
    expect(invoke).toHaveBeenLastCalledWith('batch_applique', { doc: 'd1', ids: ['a', 'b'] }, undefined);
    const layout = [{ index: 0, centre: { x: 0, y: 0 }, base: { x: 0, y: 1 }, angle_deg: 0, box: { min: { x: 0, y: 0 }, max: { x: 1, y: 1 } } }];
    invoke.mockResolvedValueOnce(layout);
    expect(await e.glyphLayout!('t1')).toEqual(layout);
    expect(invoke).toHaveBeenLastCalledWith('glyph_layout', { doc: 'd1', id: 't1' }, undefined);
  });

  it('roster and hooping exports come back as files with their own bytes', async () => {
    const e = await engine();
    invoke.mockResolvedValueOnce(buf({ files: [{ name: 'Ali.dst', length: 2 }, { name: 'Ayşe.dst', length: 3 }] }, new Uint8Array([1, 2, 3, 4, 5])));
    const files = await e.exportRoster!('dst', { combined: false, colorway: 1 });
    expect(files.map((f) => f.name)).toEqual(['Ali.dst', 'Ayşe.dst']);
    expect(Array.from(files[1].bytes)).toEqual([3, 4, 5]);
    expect(files[1].bytes.buffer.byteLength).toBe(3);
    expect(invoke).toHaveBeenLastCalledWith('export_roster', { doc: 'd1', format: 'dst', options: { combined: false, colorway: 1 } }, undefined);

    invoke.mockResolvedValueOnce(buf({ files: [{ name: 'Rose - 1 of 1.pes', length: 1 }] }, new Uint8Array([9])));
    expect((await e.exportHoopings!('pes')).map((f) => f.name)).toEqual(['Rose - 1 of 1.pes']);
    expect(invoke).toHaveBeenLastCalledWith('export_hoopings', { doc: 'd1', format: 'pes', options: null }, undefined);
    expect(() => decodeNamedFiles(buf({ files: [{ name: 'x', length: 9 }] }, new Uint8Array(2)))).toThrow(/exceed/);
  });

  it('hooping plan (with preview) and hooping pattern', async () => {
    const e = await engine();
    const plan = { hoopings: [{ id: 'h', stitch_count: 10, color_count: 1, outlines: [] }], uncovered: [], warnings: [] };
    invoke.mockResolvedValueOnce(plan);
    expect(await e.hoopingPlan!()).toEqual(plan);
    expect(invoke).toHaveBeenLastCalledWith('hooping_plan', { doc: 'd1', preview: null }, undefined);
    const settings = { overlap: 2, prefer_edges: true, registration_marks: true, baste_each: false };
    invoke.mockResolvedValueOnce(plan);
    await e.hoopingPlan!({ settings });
    expect(invoke).toHaveBeenLastCalledWith('hooping_plan', { doc: 'd1', preview: { settings } }, undefined);

    const record = new Uint8Array(12);
    new DataView(record.buffer).setFloat32(0, 1.5, true);
    invoke.mockResolvedValueOnce(buf({ revision: 4, threads: [{ color: '#ff0000', name: 'Red' }], commands: 1 }, record));
    const p = await e.hoopingPattern!(1);
    expect(p.revision).toBe(4);
    expect(new Float32Array(p.buffer)[0]).toBe(1.5);
    expect(invoke).toHaveBeenLastCalledWith('hooping_pattern', { doc: 'd1', index: 1 }, undefined);

    // D-96: the top stitching for Final look, with or without a colourway command
    invoke.mockResolvedValueOnce(buf({ revision: 4, threads: [{ color: '#ff0000', name: 'Red' }], commands: 1 }, record));
    expect((await e.topPattern!()).revision).toBe(4);
    expect(invoke).toHaveBeenLastCalledWith('top_pattern', { doc: 'd1', command: null }, undefined);
    const command = { type: 'set_palette' as const, palette: [] };
    invoke.mockResolvedValueOnce(buf({ revision: 4, threads: [], commands: 1 }, record));
    await e.topPattern!(command);
    expect(invoke).toHaveBeenLastCalledWith('top_pattern', { doc: 'd1', command }, undefined);
  });

  it('motifs: built-ins asked once, motif from an object', async () => {
    const e = await engine();
    const list = [{ id: 'builtin:leaf', name: 'Leaf', kind: 'motif', path: { subpaths: [] } }];
    invoke.mockResolvedValueOnce(list);
    expect(await e.builtinMotifs!()).toEqual(list);
    const calls = invoke.mock.calls.length;
    expect(await e.builtinMotifs!()).toEqual(list);
    expect(invoke.mock.calls.length).toBe(calls);
    invoke.mockResolvedValueOnce({ id: 'motif-1', name: 'Wave', kind: 'motif', path: { subpaths: [] } });
    expect((await e.motifFromObject!('r1')).id).toBe('motif-1');
    expect(invoke).toHaveBeenLastCalledWith('motif_from_object', { doc: 'd1', id: 'r1' }, undefined);
  });

  it('wave Z: simplify design and swatches return the engine results', async () => {
    const e = await engine();
    const totals = { threads: 2, color_changes: 1, trims: 3, stitches: 900, time_s: 120 };
    const result = { before: totals, after: { ...totals, trims: 1 }, commands: [] };
    invoke.mockResolvedValueOnce(result);
    expect(await e.simplifyDesign!({ group_threads: true, connect_mm: 3 })).toEqual(result);
    expect(invoke).toHaveBeenLastCalledWith('simplify_design', { doc: 'd1', options: { group_threads: true, connect_mm: 3 } }, undefined);
    const converted = { objects: 0, report: {}, commands: [] };
    invoke.mockResolvedValueOnce(converted);
    expect(await e.convertStitches!(['o1'])).toEqual(converted);
    expect(invoke).toHaveBeenLastCalledWith('convert_stitches', { doc: 'd1', ids: ['o1'] }, undefined);
    invoke.mockResolvedValueOnce([]);
    const options = { param: 'spacing' as const, from: 0.3, to: 0.6, steps: 4 };
    expect(await e.makeSwatches!('o1', options)).toEqual([]);
    expect(invoke).toHaveBeenLastCalledWith('make_swatches', { doc: 'd1', id: 'o1', options }, undefined);
    invoke.mockResolvedValueOnce({ needle_drops: 900 });
    expect(await e.measure!()).toEqual({ needle_drops: 900 });
    expect(invoke).toHaveBeenLastCalledWith('measure', { doc: 'd1' }, undefined);
    invoke.mockResolvedValueOnce([]);
    expect(await e.cuts!()).toEqual([]);
    expect(invoke).toHaveBeenLastCalledWith('cuts', { doc: 'd1' }, undefined);
  });

  it('lace warnings pass through validate unchanged', async () => {
    const e = await engine();
    const w = [{ severity: 'warning', code: 'lace_island', message: 'Free-standing lace: …', object: null, position: { x: 1, y: 2 } }];
    invoke.mockResolvedValueOnce(w);
    expect(await e.validate()).toEqual(w);
  });
});
