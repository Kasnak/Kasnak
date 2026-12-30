import { beforeEach, describe, expect, it, vi } from 'vitest';
import { open, save } from '@tauri-apps/plugin-dialog';
import { FRAME_MAGIC, decodeFrame, framePayload } from './frame';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
const eventHandlers: (() => void)[] = [];
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (_event: string, handler: () => void) => {
    eventHandlers.push(handler);
    return () => undefined;
  },
}));

const { createDesktopHost, createMobileHost } = await import('./host');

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

describe('desktop host', () => {
  beforeEach(() => invoke.mockReset());

  it('startupFile returns the launch file once, then null', async () => {
    const host = createDesktopHost({ kasRevisions: new WeakMap(), activeDoc: 'doc-1' });
    invoke.mockResolvedValueOnce(frame({ name: 'gül.kas', path: 'C:\\d\\gül.kas' }, new Uint8Array([80, 75])));
    invoke.mockResolvedValueOnce(new ArrayBuffer(0));
    const first = await host.startupFile!();
    expect(invoke).toHaveBeenCalledWith('startup_file', undefined, undefined);
    expect(first?.name).toBe('gül.kas');
    expect(first?.path).toBe('C:\\d\\gül.kas');
    expect(Array.from(first!.bytes)).toEqual([80, 75]);
    expect(await host.startupFile!()).toBeNull();
  });

  it('takeRecovery decodes the frame and maps an empty body to null', async () => {
    const host = createDesktopHost({ kasRevisions: new WeakMap(), activeDoc: 'doc-1' });
    invoke.mockResolvedValueOnce(frame({ savedAt: '2026-10-17T06:00:00Z', name: 'Rose' }, new Uint8Array([1])));
    expect(await host.takeRecovery()).toEqual({
      savedAt: '2026-10-17T06:00:00Z',
      name: 'Rose',
      bytes: new Uint8Array([1]),
    });
    invoke.mockResolvedValueOnce(new ArrayBuffer(0));
    expect(await host.takeRecovery()).toBeNull();
  });

  it('saving a .kas marks the written revision as saved', async () => {
    const kasRevisions = new WeakMap<Uint8Array, { doc: string; revision: number }>();
    const data = new Uint8Array([1, 2]);
    kasRevisions.set(data, { doc: 'doc-2', revision: 7 });
    const host = createDesktopHost({ kasRevisions, activeDoc: 'doc-1' });
    invoke.mockResolvedValue(null);
    const saved = await host.saveFile({ defaultName: 'x.kas', filters: [], data, path: 'C:\\d\\rose.kas' });
    expect(saved).toEqual({ name: 'rose.kas', path: 'C:\\d\\rose.kas' });
    expect(invoke).toHaveBeenNthCalledWith(1, 'write_file', data, {
      headers: { 'x-kasnak-name': encodeURIComponent('C:\\d\\rose.kas') },
    });
    expect(invoke).toHaveBeenNthCalledWith(2, 'mark_saved', { doc: 'doc-2', revision: 7, name: 'rose.kas' }, undefined);
  });

  it('errors become DesktopIpcError with the Rust message', async () => {
    const host = createDesktopHost({ kasRevisions: new WeakMap(), activeDoc: 'doc-1' });
    invoke.mockRejectedValueOnce('cannot read gül.kas: access denied');
    await expect(host.startupFile!()).rejects.toMatchObject({
      name: 'DesktopIpcError',
      command: 'startup_file',
      message: 'cannot read gül.kas: access denied',
    });
  });

  it('autosaves per document and clears by docKey', async () => {
    const host = createDesktopHost({ kasRevisions: new WeakMap(), activeDoc: 'doc-1' });
    invoke.mockResolvedValue(null);
    const kas = new Uint8Array([9]);
    await host.autosave('Gül', kas, 'doc-7');
    expect(invoke).toHaveBeenLastCalledWith('autosave', kas, {
      headers: { 'x-kasnak-name': encodeURIComponent('Gül'), 'x-kasnak-doc': 'doc-7' },
    });
    await host.autosave('Legacy', kas);
    expect(invoke).toHaveBeenLastCalledWith('autosave', kas, { headers: { 'x-kasnak-name': 'Legacy' } });
    await host.clearRecovery('doc-7');
    expect(invoke).toHaveBeenLastCalledWith('clear_recovery', { docKey: 'doc-7' }, undefined);
    await host.clearRecovery();
    expect(invoke).toHaveBeenLastCalledWith('clear_recovery', { docKey: null }, undefined);
  });

  it('takeRecoveries splits the concatenated payload', async () => {
    const host = createDesktopHost({ kasRevisions: new WeakMap(), activeDoc: 'doc-1' });
    const items = [
      { savedAt: '2026-10-17T07:00:00Z', name: 'B', docKey: 'b', offset: 0, length: 2 },
      { savedAt: '2026-10-17T06:00:00Z', name: 'A', docKey: 'a', offset: 2, length: 3 },
    ];
    invoke.mockResolvedValueOnce(frame({ items }, new Uint8Array([1, 2, 3, 4, 5])));
    const list = await host.takeRecoveries!();
    expect(list.map((r) => [r.docKey, r.name, Array.from(r.bytes)])).toEqual([
      ['b', 'B', [1, 2]],
      ['a', 'A', [3, 4, 5]],
    ]);
    invoke.mockResolvedValueOnce(frame({ items: [{ ...items[0], length: 99 }] }, new Uint8Array([1])));
    await expect(host.takeRecoveries!()).rejects.toThrow(/invalid recovery frame/);
  });

  it('onOpenFiles delivers queued files on subscribe and on every event', async () => {
    const host = createDesktopHost({ kasRevisions: new WeakMap(), activeDoc: 'doc-1' });
    const queue = [['C:/d/a.kas'], ['C:/d/b.dst', 'C:/d/c.svg']];
    invoke.mockImplementation(async (cmd: string, args?: { path?: string }) => {
      if (cmd === 'take_open_files') return queue.shift() ?? [];
      if (cmd === 'read_file') return new TextEncoder().encode(args?.path ?? '').buffer;
      return null;
    });
    const received: string[][] = [];
    const stop = host.onOpenFiles!((files) => received.push(files.map((f) => `${f.name}@${f.path}`)));
    await vi.waitFor(() => expect(received.length).toBe(1));
    eventHandlers.at(-1)!();
    await vi.waitFor(() => expect(received.length).toBe(2));
    expect(received).toEqual([['a.kas@C:/d/a.kas'], ['b.dst@C:/d/b.dst', 'c.svg@C:/d/c.svg']]);
    stop();
    invoke.mockReset();
  });

  it('crash logs go through crash_report_write / crash_status (MA-15)', async () => {
    const host = createDesktopHost({ kasRevisions: new WeakMap(), activeDoc: 'doc-1' });
    invoke.mockResolvedValueOnce(null);
    await host.crashes!.write('UI crash: Error: boom');
    expect(invoke).toHaveBeenCalledWith('crash_report_write', { text: 'UI crash: Error: boom' }, undefined);
    const status = { os: 'Windows 11 10.0.26100 (x86_64)', folder: 'C:/x/crashes', latest: null, uncleanExit: true };
    invoke.mockResolvedValueOnce(status);
    expect(await host.crashes!.status()).toEqual(status);
    expect(invoke).toHaveBeenLastCalledWith('crash_status', undefined, undefined);
  });
});

describe('phone and tablet host (D-121)', () => {
  const shared = () => ({ kasRevisions: new WeakMap<Uint8Array, { doc: string; revision: number }>(), activeDoc: 'doc-1' });
  const uri = 'content://com.android.providers.downloads.documents/document/42';
  const answers = (map: Record<string, unknown>) => invoke.mockImplementation(async (cmd: string) => map[cmd]);

  beforeEach(() => {
    invoke.mockReset();
    vi.mocked(open).mockReset();
    vi.mocked(save).mockReset();
  });

  it('opens by address: the real name, no filters, and no path to overwrite', async () => {
    vi.mocked(open).mockResolvedValue(uri as never);
    answers({ file_name: 'gül.dst', read_file: new Uint8Array([1, 2]).buffer });
    const file = await createMobileHost(shared()).openFile({ filters: [{ name: 'Tajima', extensions: ['dst'] }] });
    expect(open).toHaveBeenCalledWith({ multiple: false, directory: false });
    expect(file).toEqual({ name: 'gül.dst', bytes: new Uint8Array([1, 2]) });
  });

  it('a saved file can be saved again without asking', async () => {
    vi.mocked(save).mockResolvedValue(uri);
    answers({ file_name: 'rose.kas' });
    const host = createMobileHost(shared());
    const options = { defaultName: 'rose.kas', filters: [], data: new Uint8Array([7]) };
    const saved = await host.saveFile(options);
    expect(saved).toEqual({ name: 'rose.kas', path: uri });
    await host.saveFile({ ...options, path: saved!.path });
    expect(save).toHaveBeenCalledTimes(1);
    expect(invoke.mock.calls.filter(([cmd]) => cmd === 'write_file')).toHaveLength(2);
    expect(invoke.mock.calls.filter(([cmd]) => cmd === 'mark_saved')).toHaveLength(2);
  });

  it('says the type of a new file, or Android puts "(1)" behind the ending of the second one', async () => {
    vi.mocked(save).mockResolvedValue(null);
    const types: unknown[] = [];
    for (const defaultName of ['rose.kas', 'rose.dst', 'rose.PNG', 'rose.csv', 'no ending']) {
      await createMobileHost(shared()).saveFile({ defaultName, filters: [], data: new Uint8Array([7]) });
      types.push(vi.mocked(save).mock.lastCall![0]!.filters![0].extensions);
    }
    const other = ['application/octet-stream'];
    expect(types).toEqual([other, other, ['png'], ['csv'], other]);
  });

  it('shares files on Android as one frame', async () => {
    vi.stubGlobal('navigator', { userAgent: 'Mozilla/5.0 (Linux; Android 15)' });
    answers({});
    await createMobileHost(shared()).shareFiles!([
      { name: 'rose.dst', data: new Uint8Array([1, 2]) },
      { name: 'rose.png', data: new Uint8Array([3]) },
    ]);
    vi.unstubAllGlobals();
    const [cmd, body] = invoke.mock.calls[0] as [string, Uint8Array];
    expect(cmd).toBe('share_files');
    const sent = decodeFrame<{ name: string; length: number }[]>(body.buffer as ArrayBuffer);
    expect(sent.header).toEqual([{ name: 'rose.dst', length: 2 }, { name: 'rose.png', length: 1 }]);
    expect(Array.from(framePayload(body.buffer as ArrayBuffer, sent))).toEqual([1, 2, 3]);
  });

  it('leaves out what phones do not have', () => {
    const host = createMobileHost(shared());
    for (const member of ['library', 'removableDrives', 'revealPath', 'pickFolder', 'writeFile', 'updates', 'window', 'appMenu'] as const) {
      expect(host[member]).toBeUndefined();
    }
  });
});
