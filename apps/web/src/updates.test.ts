// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { webUpdates } from './updates';

const page = (version: string | null) => `<html><head>${version ? `<meta name="kasnak-version" content="${version}" />` : ''}</head></html>`;
const serve = (html: string, status = 200) => vi.stubGlobal('fetch', vi.fn(async () => new Response(html, { status })));

describe('Kasnak Web updates', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('offers the version the server has when it differs, past every cache', async () => {
    serve(page('0.8.0'));
    expect(await webUpdates('0.7.9').check()).toEqual({ version: '0.8.0' });
    expect(fetch).toHaveBeenCalledWith('./', { cache: 'no-store' });
    serve(page('0.7.9'));
    expect(await webUpdates('0.7.9').check()).toBeNull();
  });

  it('says nothing when the page names no version, and fails when the server does', async () => {
    serve(page(null));
    expect(await webUpdates('0.7.9').check()).toBeNull();
    serve('', 503);
    await expect(webUpdates('0.7.9').check()).rejects.toThrow('503');
  });

  it('installs by reloading', async () => {
    const reload = vi.fn();
    await webUpdates('0.7.9', reload).install();
    expect(reload).toHaveBeenCalledTimes(1);
  });
});
