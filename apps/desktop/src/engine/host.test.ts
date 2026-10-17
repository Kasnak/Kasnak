import { beforeEach, describe, expect, it, vi } from 'vitest';
import { FRAME_MAGIC } from './frame';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));

const { createDesktopHost } = await import('./host');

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
    const host = createDesktopHost(new WeakMap());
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
    const host = createDesktopHost(new WeakMap());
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
    const revisions = new WeakMap<Uint8Array, number>();
    const data = new Uint8Array([1, 2]);
    revisions.set(data, 7);
    const host = createDesktopHost(revisions);
    invoke.mockResolvedValue(null);
    const saved = await host.saveFile({ defaultName: 'x.kas', filters: [], data, path: 'C:\\d\\rose.kas' });
    expect(saved).toEqual({ name: 'rose.kas', path: 'C:\\d\\rose.kas' });
    expect(invoke).toHaveBeenNthCalledWith(1, 'write_file', data, {
      headers: { 'x-kasnak-name': encodeURIComponent('C:\\d\\rose.kas') },
    });
    expect(invoke).toHaveBeenNthCalledWith(2, 'mark_saved', { revision: 7, name: 'rose.kas' }, undefined);
  });

  it('errors become DesktopIpcError with the Rust message', async () => {
    const host = createDesktopHost(new WeakMap());
    invoke.mockRejectedValueOnce('cannot read gül.kas: access denied');
    await expect(host.startupFile!()).rejects.toMatchObject({
      name: 'DesktopIpcError',
      command: 'startup_file',
      message: 'cannot read gül.kas: access denied',
    });
  });
});
