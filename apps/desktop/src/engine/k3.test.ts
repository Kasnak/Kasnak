// Wave K3 wiring of the desktop adapter: engine calls, design library and host services, AI.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ReportRequest } from '@kasnak/engine-api';
import { FRAME_MAGIC, decodeFrame, encodeFrame } from './frame';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
type Handler = (event: { payload: unknown }) => void;
const listeners = new Map<string, Set<Handler>>();
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (name: string, handler: Handler) => {
    if (!listeners.has(name)) listeners.set(name, new Set());
    listeners.get(name)!.add(handler);
    return () => listeners.get(name)!.delete(handler);
  },
}));
const emit = (name: string, payload: unknown) => {
  for (const h of listeners.get(name) ?? []) h({ payload });
};

const { createDesktopEngine, encodeReportRequest } = await import('./engine');
const { PROGRESS_EVENT } = await import('./library');

function frame(header: unknown, payload: Uint8Array): ArrayBuffer {
  return encodeFrame(header, [payload]).slice().buffer;
}

async function engine() {
  invoke.mockResolvedValueOnce({ documents: ['d1'], active: 'd1' });
  return createDesktopEngine();
}

const bytes = (b: unknown) => Array.from(b as Uint8Array);
const text = (b: unknown) => new TextDecoder().decode(b as Uint8Array);

describe('K3 engine calls (desktop)', () => {
  beforeEach(() => invoke.mockReset());

  it('openFile sends import options only when given', async () => {
    const e = await engine();
    invoke.mockResolvedValue(['o1']);
    const data = new Uint8Array([1, 2]);
    await e.openFile('a.dst', data);
    expect(invoke).toHaveBeenLastCalledWith('open_file', data, { headers: { 'x-kasnak-doc': 'd1', 'x-kasnak-name': 'a.dst' } });
    const options = { min_stitch: 0.3, merge_same_color: true, thread_chart: 'user-1', lenient: true };
    await e.openFile('ç.dst', data, options);
    expect(invoke).toHaveBeenLastCalledWith('open_file', data, {
      headers: {
        'x-kasnak-doc': 'd1',
        'x-kasnak-name': encodeURIComponent('ç.dst'),
        'x-kasnak-options': encodeURIComponent(JSON.stringify(options)),
      },
    });
  });

  it('exportMachine passes the colorway; renderPng passes options through', async () => {
    const e = await engine();
    invoke.mockResolvedValue(new Uint8Array([9]).buffer);
    expect(bytes(await e.exportMachine('tap', { colorway: 2 }))).toEqual([9]);
    expect(invoke).toHaveBeenLastCalledWith('export_machine', { doc: 'd1', format: 'tap', options: { colorway: 2 } }, undefined);
    await e.exportMachine('dst');
    expect(invoke).toHaveBeenLastCalledWith('export_machine', { doc: 'd1', format: 'dst', options: null }, undefined);
    await e.renderPng({ width_px: 10, colorway: 1 });
    expect(invoke).toHaveBeenLastCalledWith('render_png', { doc: 'd1', options: { width_px: 10, colorway: 1 } }, undefined);
  });

  it('report sends the logo and mock-up as bytes in one frame', async () => {
    const e = await engine();
    invoke.mockResolvedValue(new TextEncoder().encode('%PDF-1.7').buffer);
    const logo = new Uint8Array([0x89, 0x50, 0x4e, 0x47]);
    const mockup = new Uint8Array([0xff, 0xd8, 0xff]);
    const request: ReportRequest = { kind: 'approval', colorway: 1, page: 'letter', company: 'Atölye', logo, mockup_png: mockup };
    const pdf = await e.report!(request);
    expect(text(pdf)).toBe('%PDF-1.7');
    const [cmd, body, options] = invoke.mock.lastCall!;
    expect(cmd).toBe('report');
    expect(options).toEqual({ headers: { 'x-kasnak-doc': 'd1' } });
    const u8 = body as Uint8Array;
    const f = decodeFrame<{ request: Record<string, unknown>; logo: number; mockup: number }>(u8.slice().buffer);
    expect(f.header).toEqual({ request: { kind: 'approval', colorway: 1, page: 'letter', company: 'Atölye' }, logo: 4, mockup: 3 });
    expect(Array.from(u8.subarray(f.payloadOffset))).toEqual([...logo, ...mockup]);
    // Without images.
    const plain = encodeReportRequest({ kind: 'worksheet' });
    const g = decodeFrame<{ logo: number | null; mockup: number | null }>(plain.slice().buffer);
    expect([g.header.logo, g.header.mockup, g.payloadLength]).toEqual([null, null, 0]);
    expect(new DataView(plain.buffer).getUint32(0, true)).toBe(FRAME_MAGIC);
  });

  it('vector export / import, charts, import report and defaults', async () => {
    const e = await engine();
    invoke.mockResolvedValueOnce(new TextEncoder().encode('<svg/>').buffer);
    expect(text(await e.exportVector!({ format: 'svg', content: 'outlines', mirror: true }))).toBe('<svg/>');
    expect(invoke).toHaveBeenLastCalledWith('export_vector', { doc: 'd1', options: { format: 'svg', content: 'outlines', mirror: true } }, undefined);

    invoke.mockResolvedValueOnce(['v1']);
    const pdf = new Uint8Array([0x25, 0x50]);
    expect(await e.importVector!('art.ai', pdf, { target_width_mm: 80 })).toEqual(['v1']);
    expect(invoke).toHaveBeenLastCalledWith('import_vector', pdf, {
      headers: { 'x-kasnak-doc': 'd1', 'x-kasnak-name': 'art.ai', 'x-kasnak-options': encodeURIComponent('{"target_width_mm":80}') },
    });

    const charts = [{ id: 'user-1', name: 'Mine', threads: [{ color: '#ff0000', name: 'Red' }] }];
    invoke.mockResolvedValueOnce(null);
    await e.setUserCharts!(charts);
    expect(invoke).toHaveBeenLastCalledWith('set_user_charts', { charts }, undefined);

    invoke.mockResolvedValueOnce({ revision: 7, canUndo: true });
    expect((await e.upgradeDefaults!()).revision).toBe(7);
    expect(invoke).toHaveBeenLastCalledWith('upgrade_defaults', { doc: 'd1' }, undefined);

    invoke.mockResolvedValueOnce(null);
    expect(await e.lastImportReport!()).toBeNull();
    expect(invoke).toHaveBeenLastCalledWith('last_import_report', { doc: 'd1' }, undefined);

    const csv = new TextEncoder().encode('name,hex\nRed,#ff0000\n');
    invoke.mockResolvedValueOnce({ chart: charts[0], brand: null, skipped: [] });
    expect((await e.parseThreadChart!('my.csv', csv)).chart.id).toBe('user-1');
    expect(invoke).toHaveBeenLastCalledWith('parse_thread_chart', csv, { headers: { 'x-kasnak-name': 'my.csv' } });

    invoke.mockResolvedValueOnce([]);
    await e.conversionTable!('madeira-polyneon', 'user-1');
    expect(invoke).toHaveBeenLastCalledWith('conversion_table', { fromId: 'madeira-polyneon', toId: 'user-1' }, undefined);
  });
});

describe('K3 host services (desktop)', () => {
  beforeEach(() => {
    invoke.mockReset();
    listeners.clear();
  });

  it('offers the library and the other host services', async () => {
    const e = await engine();
    const h = e.host;
    expect(h.library).toBeDefined();
    for (const k of ['removableDrives', 'writeFile', 'writeNewFile', 'revealPath', 'pickFolder'] as const) expect(typeof h[k]).toBe('function');
  });

  it('library calls', async () => {
    const lib = (await engine()).host.library!;
    invoke.mockResolvedValueOnce(['C:\\Designs']);
    expect(await lib.folders()).toEqual(['C:\\Designs']);
    expect(invoke).toHaveBeenLastCalledWith('library_folders', undefined, undefined);
    invoke.mockResolvedValueOnce(null);
    expect(await lib.addFolder()).toBeNull();
    expect(invoke).toHaveBeenLastCalledWith('library_add_folder', { title: null }, undefined);
    invoke.mockResolvedValueOnce(null);
    await lib.removeFolder('C:\\Designs');
    expect(invoke).toHaveBeenLastCalledWith('library_remove_folder', { path: 'C:\\Designs' }, undefined);

    invoke.mockResolvedValueOnce(new ArrayBuffer(0));
    expect(await lib.thumbnail('C:\\Designs\\a.dst', 256)).toBeNull();
    expect(invoke).toHaveBeenLastCalledWith('library_thumbnail', { path: 'C:\\Designs\\a.dst', sizePx: 256 }, undefined);
    invoke.mockResolvedValueOnce(new Uint8Array([0xff, 0xd8]).buffer);
    expect(bytes(await lib.thumbnail('C:\\Designs\\a.kas', 128))).toEqual([0xff, 0xd8]);

    invoke.mockResolvedValueOnce(frame({ name: 'a.dst', path: 'C:\\Designs\\a.dst' }, new Uint8Array([1, 2, 3])));
    const f = await lib.open('C:\\Designs\\a.dst');
    expect(f.name).toBe('a.dst');
    expect(f.path).toBe('C:\\Designs\\a.dst');
    expect(bytes(f.bytes)).toEqual([1, 2, 3]);

    invoke.mockResolvedValueOnce(new TextEncoder().encode('%PDF').buffer);
    expect(text(await lib.contactSheet(['C:\\Designs\\a.dst'], { page: 'letter', language: 'tr' }))).toBe('%PDF');
    expect(invoke).toHaveBeenLastCalledWith('library_contact_sheet', { paths: ['C:\\Designs\\a.dst'], options: { page: 'letter', language: 'tr' } }, undefined);

    invoke.mockResolvedValueOnce(null);
    await lib.reveal('C:\\Designs\\a.dst');
    expect(invoke).toHaveBeenLastCalledWith('reveal_path', { path: 'C:\\Designs\\a.dst' }, undefined);
  });

  it('scan and convert forward their own progress events only', async () => {
    const lib = (await engine()).host.library!;
    const seen: [number, number][] = [];
    invoke.mockImplementationOnce(async (_cmd: string, args: { task: string }) => {
      emit(PROGRESS_EVENT, { task: 'someone-else', done: 9, total: 9 });
      emit(PROGRESS_EVENT, { task: args.task, done: 1, total: 2 });
      emit(PROGRESS_EVENT, { task: args.task, done: 2, total: 2 });
      return [{ path: 'C:\\D\\a.dst' }];
    });
    const entries = await lib.scan('C:\\D', (d, t) => seen.push([d, t]));
    expect(entries).toHaveLength(1);
    expect(seen).toEqual([[1, 2], [2, 2]]);
    expect(listeners.get(PROGRESS_EVENT)?.size ?? 0).toBe(0); // unsubscribed
    const [, args] = invoke.mock.lastCall!;
    expect((args as { folder: string }).folder).toBe('C:\\D');

    invoke.mockResolvedValueOnce([]);
    await lib.scan();
    expect(invoke).toHaveBeenLastCalledWith('library_scan', { folder: null, task: null }, undefined);

    invoke.mockResolvedValueOnce([{ path: 'a', output: 'b', error: null }]);
    const options = { outDir: 'E:\\Pfaff', machine: 'pfaff-creative-1.5', import: { lenient: true } };
    await lib.convert(['a'], 'vp3', options);
    expect(invoke).toHaveBeenLastCalledWith('library_convert', { paths: ['a'], format: 'vp3', options, task: null }, undefined);
    const progress: number[] = [];
    invoke.mockImplementationOnce(async (_cmd: string, args: { task: string }) => {
      emit(PROGRESS_EVENT, { task: args.task, done: 1, total: 1 });
      return [];
    });
    await lib.convert(['a'], 'dst', undefined, (d) => progress.push(d));
    expect(progress).toEqual([1]);
  });

  it('drives, writeFile, writeNewFile, revealPath, pickFolder', async () => {
    const h = (await engine()).host;
    invoke.mockResolvedValueOnce([{ path: 'E:\\', label: 'STICK (E:)' }]);
    expect(await h.removableDrives!()).toEqual([{ path: 'E:\\', label: 'STICK (E:)' }]);
    expect(invoke).toHaveBeenLastCalledWith('removable_drives', undefined, undefined);
    invoke.mockResolvedValueOnce(null);
    const data = new Uint8Array([7]);
    await h.writeFile!('E:\\Pfaff\\gül.vp3', data);
    expect(invoke).toHaveBeenLastCalledWith('write_file', data, { headers: { 'x-kasnak-name': encodeURIComponent('E:\\Pfaff\\gül.vp3') } });
    invoke.mockResolvedValueOnce('D:\\Out\\rose (2).pes');
    expect(await h.writeNewFile!('D:\\Out\\rose.pes', data)).toBe('D:\\Out\\rose (2).pes');
    expect(invoke).toHaveBeenLastCalledWith('write_new_file', data, { headers: { 'x-kasnak-name': encodeURIComponent('D:\\Out\\rose.pes') } });
    invoke.mockResolvedValueOnce(null);
    await h.revealPath!('E:\\Pfaff\\gül.vp3');
    expect(invoke).toHaveBeenLastCalledWith('reveal_path', { path: 'E:\\Pfaff\\gül.vp3' }, undefined);
    invoke.mockResolvedValueOnce('D:\\Out');
    expect(await h.pickFolder!({ title: 'Where?' })).toBe('D:\\Out');
    expect(invoke).toHaveBeenLastCalledWith('pick_folder', { title: 'Where?' }, undefined);
  });
});

describe('K3 AI (desktop)', () => {
  beforeEach(() => invoke.mockReset());

  it('suggestRegions sends the image as bytes, provider and regions in headers', async () => {
    const ai = (await engine()).ai!;
    const image = new Uint8Array([0x89, 0x50]);
    invoke.mockResolvedValueOnce({ reply: 'ok', proposal: null, changes: [], usage: null });
    expect((await ai.suggestRegions!('ollama-local', image, ['r1', 'r2'])).reply).toBe('ok');
    expect(invoke).toHaveBeenLastCalledWith('ai_suggest_regions', image, {
      headers: { 'x-kasnak-name': 'ollama-local', 'x-kasnak-options': encodeURIComponent('["r1","r2"]') },
    });
  });
});
