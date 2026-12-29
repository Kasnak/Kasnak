// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn(async (..._args: unknown[]) => null);
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
const { call } = await import('./ipc');

afterEach(() => vi.unstubAllEnvs());

describe('file bytes to the Rust side', () => {
  const bytes = new Uint8Array([0x50, 0x4b, 0, 0xff]);

  it('go as they are on computers and iOS', async () => {
    await call('write_file', bytes, { a: 'b' });
    expect(invoke).toHaveBeenLastCalledWith('write_file', bytes, { headers: { a: 'b' } });
  });

  it('go as base64 on Android, whose web view hides request bodies', async () => {
    vi.stubEnv('TAURI_ENV_PLATFORM', 'android');
    await call('write_file', bytes, { a: 'b' });
    expect(invoke).toHaveBeenLastCalledWith('write_file', { base64: 'UEsA/w==' }, { headers: { a: 'b' } });
    await call('write_file', new Uint8Array(0));
    expect(invoke).toHaveBeenLastCalledWith('write_file', { base64: '' }, undefined);
    await call('load_setting', { key: 'x' });
    expect(invoke).toHaveBeenLastCalledWith('load_setting', { key: 'x' }, undefined);
  });
});
